use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use serde_json::Value;
use sha2::{Digest, Sha256};

pub fn check_sail_documents(docs: &BTreeMap<String, Value>) {
    for (library, doc) in docs {
        assert_eq!(doc["format"], "solcore.sail/1", "{library}");
        check_hash(library, doc);

        // A definition in an emitted but undeclared library cannot resolve a reference.
        let mut visible = vec![doc];
        for dep in items(&doc["depends"]) {
            let name = string(&dep["library"]);
            let dependency = docs
                .get(name)
                .unwrap_or_else(|| panic!("{library}: dependency {name} was not emitted"));
            assert_eq!(
                dep["hash"], dependency["hash"],
                "{library}: dependency {name}"
            );
            visible.push(dependency);
        }
        let defs = Definitions {
            adts: index(&visible, "adts"),
            traits: index(&visible, "traits"),
            impls: index(&visible, "impls"),
            functions: index(&visible, "functions"),
            contracts: index(&visible, "contracts"),
        };

        for adt in items(&doc["adts"]) {
            DefinitionCheck::new(&defs, adt, 0).check(adt);
        }
        for trait_def in items(&doc["traits"]) {
            let mut check = DefinitionCheck::new(&defs, trait_def, 0);
            check.walk(&trait_def["head"], None);
            check.walk(&trait_def["supers"], None);
            for method in trait_def.get("methods").into_iter().flat_map(items) {
                DefinitionCheck::new(&defs, method, check.type_params).check(method);
            }
        }
        for implementation in items(&doc["impls"]) {
            let check = DefinitionCheck::new(&defs, implementation, 0);
            let name = string(&implementation["name"]);
            let trait_def = implementation["head"]["trait"]
                .as_str()
                .map(|tr| lookup(&defs.traits, tr, "trait", name));
            if let Some(slots) = implementation.get("supers") {
                assert!(implementation.get("refused").is_none(), "{name}");
                let supers = trait_def.map_or(&[][..], |tr| items(&tr["supers"]));
                assert_eq!(items(slots).len(), supers.len(), "{name}: superclass count");
                for (proof, pred) in items(slots).iter().zip(supers) {
                    let expected = instantiate_superclass(pred, &implementation["head"]);
                    check.proves(proof, &expected);
                }
            } else {
                assert!(
                    implementation["refused"].is_string(),
                    "{name}: missing supers"
                );
            }
            for method in items(&implementation["methods"]) {
                lookup(
                    &defs.functions,
                    string(&method["function"]),
                    "function",
                    name,
                );
                if let Some(trait_def) = trait_def {
                    trait_method(trait_def, &method["method"], name);
                }
            }
            check.check(implementation);
        }
        for contract in items(&doc["contracts"]) {
            DefinitionCheck::new(&defs, contract, 0).check(contract);
            let name = string(&contract["name"]);
            for field in contract.get("fields").into_iter().flat_map(items) {
                lookup(&defs.functions, string(&field["ref"]), "field place", name);
            }
            for key in ["constructor", "deploy", "runtime"] {
                if let Some(function) = contract.get(key) {
                    lookup(&defs.functions, string(function), key, name);
                }
            }
            if let Some(fallback) = contract.get("fallback") {
                lookup(
                    &defs.functions,
                    string(&fallback["function"]),
                    "fallback function",
                    name,
                );
                assert!(
                    fallback["payable"].is_boolean(),
                    "{name}: fallback payability"
                );
            }
            for method in items(&contract["methods"]) {
                lookup(
                    &defs.functions,
                    string(&method["function"]),
                    "method function",
                    name,
                );
            }
        }
        for function in items(&doc["functions"]) {
            let name = string(&function["name"]);
            let intrinsic = name
                .strip_prefix("std:std.")
                .filter(|name| specialize::MonoIntrinsic::from_std_name(name).is_some());
            assert_eq!(function.get("intrinsic").map(string), intrinsic, "{name}");
            assert!(
                matches!(
                    (function.get("body"), function.get("refused"), intrinsic),
                    (Some(_), None, _) | (None, Some(_), None) | (None, None, Some(_))
                ),
                "{name}: expected a body, a refusal, or a bodiless intrinsic"
            );
            if let Some(body) = function.get("body") {
                items(body);
                items(&function["typeParams"]);
                items(&function["params"]);
                items(&function["preds"]);
            }
            DefinitionCheck::new(&defs, function, 0).check(function);
        }
    }
}

fn check_hash(library: &str, doc: &Value) {
    let mut content = doc.clone();
    let hash = content
        .as_object_mut()
        .expect("document object")
        .remove("hash");
    content.sort_all_objects();
    let json = serde_json::to_string(&content).expect("serialize canonical JSON");

    // The canonical representation escapes everything outside printable ASCII.
    let mut ascii = String::with_capacity(json.len());
    for ch in json.chars() {
        if (' '..='~').contains(&ch) {
            ascii.push(ch);
        } else {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(ascii, "\\u{unit:04x}").unwrap();
            }
        }
    }
    let expected = format!("{:x}", Sha256::digest(ascii.as_bytes()));
    assert_eq!(
        hash,
        Some(Value::String(expected)),
        "{library}: document hash"
    );
}

type Index<'a> = BTreeMap<&'a str, &'a Value>;

struct Definitions<'a> {
    adts: Index<'a>,
    traits: Index<'a>,
    impls: Index<'a>,
    functions: Index<'a>,
    contracts: Index<'a>,
}

fn index<'a>(docs: &[&'a Value], section: &str) -> Index<'a> {
    let mut result = BTreeMap::new();
    for doc in docs {
        for item in items(&doc[section]) {
            let name = string(&item["name"]);
            assert!(
                result.insert(name, item).is_none(),
                "duplicate {section} name {name}"
            );
        }
    }
    result
}

fn lookup<'a>(index: &Index<'a>, name: &str, kind: &str, at: &str) -> &'a Value {
    index
        .get(name)
        .unwrap_or_else(|| panic!("{at}: {kind} {name} is not defined"))
}

fn trait_method<'a>(trait_def: &'a Value, name: &Value, at: &str) -> &'a Value {
    items(&trait_def["methods"])
        .iter()
        .find(|method| method["name"] == *name)
        .unwrap_or_else(|| panic!("{at}: trait {} has no method {name}", trait_def["name"]))
}

pub fn string(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected string, got {value}"))
}

fn items(value: &Value) -> &[Value] {
    value
        .as_array()
        .unwrap_or_else(|| panic!("expected array, got {value}"))
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .unwrap_or_else(|| panic!("expected nonnegative integer, got {value}"))
}

fn checked_index(value: &Value, len: usize, kind: &str, at: &str) -> usize {
    let index = number(value);
    assert!(
        index < len as u64,
        "{at}: {kind} index {index} out of range (length {len})"
    );
    index as usize
}

// Substitute simultaneously: variables in a replacement belong to the caller.
fn substitute(ty: &Value, args: &[Value]) -> Value {
    match ty {
        Value::Object(obj) if obj.contains_key("var") => args[number(&ty["var"]) as usize].clone(),
        Value::Object(obj) => Value::Object(
            obj.iter()
                .map(|(key, value)| (key.clone(), substitute(value, args)))
                .collect(),
        ),
        Value::Array(values) => {
            Value::Array(values.iter().map(|ty| substitute(ty, args)).collect())
        }
        value => value.clone(),
    }
}

fn instantiate_superclass(pred: &Value, head: &Value) -> Value {
    let args: Vec<_> = std::iter::once(&head["main"])
        .chain(items(&head["args"]))
        .cloned()
        .collect();
    substitute(pred, &args)
}

// The solver matches dictionary predicates on value types, including nested
// type arguments. An impl for word can witness a goal for comptime<word>.
fn dictionary_types_equal(left: &Value, right: &Value) -> bool {
    if let Some(inner) = left.get("comptime") {
        return dictionary_types_equal(inner, right);
    }
    if let Some(inner) = right.get("comptime") {
        return dictionary_types_equal(left, inner);
    }
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter().all(|(k, v)| {
                    b.get(k)
                        .is_some_and(|other| dictionary_types_equal(v, other))
                })
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| dictionary_types_equal(x, y))
        }
        _ => left == right,
    }
}

#[derive(Default)]
struct Names<T> {
    bound: BTreeSet<T>,
    used: BTreeSet<T>,
}

impl<T: Ord + std::fmt::Debug> Names<T> {
    fn check(&self, at: &str, kind: &str) {
        let missing: Vec<_> = self.used.difference(&self.bound).collect();
        assert!(
            missing.is_empty(),
            "{at}: {kind} without a binder: {missing:?}"
        );
    }
}

#[derive(Default)]
struct Assembly<'a> {
    locals: Names<&'a str>,
    functions: Names<&'a str>,
}

struct DefinitionCheck<'a> {
    defs: &'a Definitions<'a>,
    name: &'a str,
    type_params: usize,
    params: usize,
    preds: &'a [Value],
    locals: Names<u64>,
}

impl<'a> DefinitionCheck<'a> {
    fn new(defs: &'a Definitions<'a>, definition: &'a Value, inherited_types: usize) -> Self {
        Self {
            defs,
            name: string(&definition["name"]),
            type_params: inherited_types
                + definition.get("typeParams").map_or(0, |ty| items(ty).len()),
            params: definition
                .get("params")
                .map_or(0, |params| items(params).len()),
            preds: definition.get("preds").map_or(&[], items),
            locals: Names::default(),
        }
    }

    fn check(mut self, definition: &'a Value) {
        self.walk(definition, None);
        self.locals.check(self.name, "local");
    }

    fn declare_local(&mut self, id: &Value) {
        assert!(
            self.locals.bound.insert(number(id)),
            "{}: local {id} declared twice",
            self.name
        );
    }

    fn proves(&self, evidence: &'a Value, expected: &Value) {
        let actual = self.evidence(evidence);
        assert!(
            dictionary_types_equal(&actual, expected),
            "{}: {evidence} proves {actual}, expected {expected}",
            self.name
        );
    }

    // Return the instantiated predicate, in the binders of the current definition.
    fn evidence(&self, evidence: &'a Value) -> Value {
        if let Some(given) = evidence.get("given") {
            self.preds[checked_index(given, self.preds.len(), "given", self.name)].clone()
        } else if let Some(implementation) = evidence.get("impl") {
            let def = lookup(&self.defs.impls, string(implementation), "impl", self.name);
            self.check_count(&evidence["sub"], &def["preds"], "impl evidence");
            self.check_count(
                &evidence["tyArgs"],
                &def["typeParams"],
                "impl type arguments",
            );
            let args = items(&evidence["tyArgs"]);
            for (sub, pred) in items(&evidence["sub"]).iter().zip(items(&def["preds"])) {
                self.proves(sub, &substitute(pred, args));
            }
            substitute(&def["head"], args)
        } else if let Some(superclass) = evidence.get("super") {
            let child = self.evidence(&superclass["of"]);
            let def = lookup(
                &self.defs.traits,
                string(&child["trait"]),
                "trait",
                self.name,
            );
            let supers = items(&def["supers"]);
            let slot = checked_index(&superclass["index"], supers.len(), "superclass", self.name);
            instantiate_superclass(&supers[slot], &child)
        } else if evidence.get("derived").is_some() {
            assert_ne!(
                evidence["pred"]["trait"], "std:Generic.Generic",
                "{}: Generic evidence must name the ADT's impl",
                self.name
            );
            for sub in items(&evidence["sub"]) {
                self.evidence(sub);
            }
            evidence["pred"].clone()
        } else if let Some(builtin) = evidence.get("builtin") {
            builtin.clone()
        } else {
            panic!("{}: evidence of no kind: {evidence}", self.name);
        }
    }

    fn check_count(&self, actual: &Value, expected: &Value, what: &str) {
        assert_eq!(
            items(actual).len(),
            items(expected).len(),
            "{}: {what} count",
            self.name
        );
    }

    fn constructor(&self, adt: &Value, index: &Value) -> &'a Value {
        let adt = lookup(&self.defs.adts, string(adt), "ADT", self.name);
        let ctors = items(&adt["ctors"]);
        &ctors[checked_index(index, ctors.len(), "constructor", self.name)]
    }

    fn walk(&mut self, node: &'a Value, mut assembly: Option<&mut Assembly<'a>>) {
        if let Some(list) = node.as_array() {
            if let Some(assembly) = assembly {
                self.yul_sequence(list, std::iter::empty(), assembly);
            } else {
                for item in list {
                    self.walk(item, None);
                }
            }
            return;
        }
        let Some(object) = node.as_object() else {
            return;
        };
        if object.len() == 1
            && let Some(var) = node.get("var")
        {
            checked_index(var, self.type_params, "type parameter", self.name);
        }
        if let Some(adt) = node["adt"].as_str() {
            lookup(&self.defs.adts, adt, "ADT", self.name);
        }
        if let Some(tr) = node["trait"].as_str() {
            lookup(&self.defs.traits, tr, "trait", self.name);
        }
        if let Some(contract) = node["contract"].as_str() {
            lookup(&self.defs.contracts, contract, "contract", self.name);
        }

        match node["k"].as_str() {
            Some("assembly") => {
                let mut names = Assembly::default();
                self.walk(&node["body"], Some(&mut names));
                names.locals.check(self.name, "Yul local");
                names.functions.check(self.name, "Yul function");
                return;
            }
            Some("let" | "var") if node.get("local").is_some() => {
                self.declare_local(&node["local"]);
            }
            Some("lambda") => {
                for param in items(&node["params"]) {
                    self.declare_local(&param["local"]);
                }
                for capture in node["captures"].as_array().into_iter().flatten() {
                    self.locals.used.insert(number(capture));
                }
            }
            Some("local") => {
                self.locals.used.insert(number(&node["local"]));
            }
            Some("param") => {
                checked_index(&node["index"], self.params, "parameter", self.name);
            }
            Some("assign") if assembly.is_none() => {
                if let Some(local) = node.get("local") {
                    self.locals.used.insert(number(local));
                } else {
                    checked_index(&node["param"], self.params, "parameter", self.name);
                }
            }
            Some("fn") => {
                let function = lookup(
                    &self.defs.functions,
                    string(&node["name"]),
                    "function",
                    self.name,
                );
                self.check_count(&node["evidence"], &function["preds"], "function evidence");
                self.check_count(
                    &node["tyArgs"],
                    &function["typeParams"],
                    "function type arguments",
                );
                let args = items(&node["tyArgs"]);
                let params: Vec<_> = items(&function["params"])
                    .iter()
                    .map(|param| substitute(&param["ty"], args))
                    .collect();
                let ret = substitute(&function["ret"], args);
                assert_eq!(
                    node["ty"],
                    serde_json::json!({"fn": {"params": params, "ret": ret}}),
                    "{}: instantiated type of {}",
                    self.name,
                    node["name"],
                );
                for evidence in items(&node["evidence"]) {
                    self.evidence(evidence);
                }
            }
            Some("method") => {
                self.evidence(&node["evidence"]);
                for evidence in items(&node["own"]) {
                    self.evidence(evidence);
                }
                if let Some(tr) = node["trait"].as_str() {
                    let method = trait_method(self.defs.traits[tr], &node["method"], self.name);
                    self.check_count(&node["own"], &method["preds"], "method evidence");
                }
            }
            Some("ctor") => {
                let ctor = self.constructor(&node["adt"], &node["index"]);
                assert_eq!(
                    node["name"], ctor["name"],
                    "{}: constructor name",
                    self.name
                );
                if let Some(args) = node.get("args") {
                    self.check_count(args, &ctor["fields"], "constructor pattern argument");
                }
            }
            Some("project") => {
                let adt = self.defs.adts[string(&node["adt"])];
                assert_eq!(
                    items(&adt["ctors"]).len(),
                    1,
                    "{}: struct constructor",
                    self.name
                );
                let ctor = self.constructor(&node["adt"], &node["ctor"]);
                let index = checked_index(
                    &node["field"],
                    items(&ctor["fields"]).len(),
                    "field",
                    self.name,
                );
                let base = &node["base"]["ty"];
                assert_eq!(base["adt"], node["adt"], "{}: projection base", self.name);
                self.check_count(&base["args"], &adt["typeParams"], "struct type arguments");
                let field_ty = substitute(&ctor["fields"][index], items(&base["args"]));
                assert_eq!(node["ty"], field_ty, "{}: projected field type", self.name);
            }
            Some("call") if node.get("callee").is_some() => {
                let callee = &node["callee"];
                match callee["k"].as_str() {
                    Some("ctor") => {
                        let ctor = self.constructor(&callee["adt"], &callee["index"]);
                        self.check_count(
                            &node["args"],
                            &ctor["fields"],
                            "constructor call argument",
                        );
                    }
                    Some("fn") => {
                        let function = lookup(
                            &self.defs.functions,
                            string(&callee["name"]),
                            "function",
                            self.name,
                        );
                        self.check_count(&node["args"], &function["params"], "function argument");
                    }
                    _ => {}
                }
                if let Some(invoke) = node.get("invoke") {
                    self.evidence(invoke);
                }
            }
            Some("lit" | "str") if node.get("via").is_some() => {
                self.evidence(&node["via"]);
            }
            Some("builtin") if node.get("evidence").is_some() => {
                self.evidence(&node["evidence"]);
            }
            _ => {}
        }
        if let Some(assembly) = assembly.as_deref_mut() {
            if node["k"] == "function" {
                assembly.functions.bound.insert(string(&node["name"]));
                let params = items(&node["params"]).iter().chain(items(&node["rets"]));
                self.yul_sequence(items(&node["body"]), params, assembly);
                return;
            }
            self.yul_names(node, assembly);
        }
        for child in object.values() {
            self.walk(child, assembly.as_deref_mut());
        }
    }

    fn yul_sequence(
        &mut self,
        list: &'a [Value],
        params: impl Iterator<Item = &'a Value>,
        assembly: &mut Assembly<'a>,
    ) {
        // Each statement list has its own scope. Function parameters and returns
        // share their body's scope; sibling blocks can reuse a name.
        let mut scope = BTreeSet::new();
        let at = self.name;
        let mut bind = |name| assert!(scope.insert(name), "{at}: Yul local {name} declared twice");
        for param in params {
            bind(string(param));
        }
        for item in list {
            if item["k"] == "let" {
                for target in items(&item["names"]) {
                    assert!(
                        target.as_object().is_some_and(|o| o.len() == 1)
                            && target["yul"].is_string(),
                        "{at}: Yul let target must declare a Yul local: {target}"
                    );
                    bind(string(&target["yul"]));
                }
            }
            self.walk(item, Some(assembly));
        }
        assembly.locals.bound.extend(scope);
    }

    fn yul_names(&mut self, node: &'a Value, assembly: &mut Assembly<'a>) {
        match node["k"].as_str() {
            Some("assign") => {
                for target in items(&node["names"]) {
                    if let Some(local) = target.get("local") {
                        self.locals.used.insert(number(local));
                    } else if let Some(index) = target.get("index") {
                        checked_index(index, self.params, "parameter", self.name);
                    } else {
                        assembly.locals.used.insert(string(&target["yul"]));
                    }
                }
            }
            Some("yul") => {
                assembly.locals.used.insert(string(&node["yul"]));
            }
            Some("call") => {
                if let Some(function) = node["name"].get("function") {
                    assembly.functions.used.insert(string(function));
                }
            }
            _ => {}
        }
    }
}
