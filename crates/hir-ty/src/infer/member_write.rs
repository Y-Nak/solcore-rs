use super::*;

/// A named field and the instantiated product types needed to preserve its siblings.
#[derive(Debug, Clone, PartialEq, Eq, Hash, salsa::SalsaValue)]
pub struct MemberProjection<'db, T = Ty<'db>> {
    pub adt: DefId<'db>,
    pub field: usize,
    pub receiver_ty: T,
    pub field_tys: Vec<T>,
}

/// The normal inferred expression for the assigned value. For a compound
/// write, the operator occurrence carries the same evidence as in a bare
/// local assignment. Only its generated operand reads the saved leaf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, salsa::SalsaValue)]
pub enum MemberWriteValue<'db> {
    Plain(Id<Expr<'db>>),
    Compound {
        operator: Id<Expr<'db>>,
        old_leaf: Id<Expr<'db>>,
    },
}

/// A write through named fields of one lexical value, in root-to-leaf order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, salsa::SalsaValue)]
pub struct MemberWrite<'db, T = Ty<'db>> {
    pub body: FuncBody<'db>,
    pub target: Id<Expr<'db>>,
    pub root: Id<Expr<'db>>,
    pub binder: hir_nameres::Resolution<'db>,
    pub projections: Vec<MemberProjection<'db, T>>,
    pub value: MemberWriteValue<'db>,
}

impl<'db> InferenceResult<'db> {
    /// The resolved lexical place for this assignment, when one was inferred.
    pub fn member_write(
        &self,
        body: FuncBody<'db>,
        target: Id<Expr<'db>>,
    ) -> Option<&MemberWrite<'db>> {
        self.member_writes
            .iter()
            .find(|w| w.body == body && w.target == target)
    }
}

/// A field-read check fills a slot only when its occurrence belongs to a write target.
pub(super) enum MemberSelection<'db> {
    Unresolved,
    ReferenceOrStaged,
    Field(MemberProjection<'db, InferTy<'db>>),
}

pub(super) type MemberSelections<'db> =
    FxHashMap<(FuncBody<'db>, Id<Expr<'db>>), MemberSelection<'db>>;

pub(super) struct MemberPath<'db> {
    root: Id<Expr<'db>>,
    fields: Vec<Id<Expr<'db>>>,
}

pub(super) enum MemberTarget<'db> {
    Binder {
        root: Id<Expr<'db>>,
        binder: hir_nameres::Resolution<'db>,
        projections: Vec<MemberProjection<'db, InferTy<'db>>>,
    },
    Temporary,
    Diagnosed,
    Outside,
}

impl<'db> InferCtx<'db> {
    pub(super) fn request_member_path(
        &mut self,
        body: FuncBody<'db>,
        mut root: Id<Expr<'db>>,
    ) -> MemberPath<'db> {
        let mut fields = Vec::new();
        while let ExprKind::Field { base, .. } = body.exprs(self.db)[root].kind {
            self.requested_members
                .insert((body, root), MemberSelection::Unresolved);
            fields.push(root);
            root = base;
        }
        fields.reverse();
        MemberPath { root, fields }
    }

    /// Consume every requested slot, including on an ill-typed path. A missing
    /// or hidden field was diagnosed by the read checker. Reference and staged
    /// projections retain their existing assignment diagnostics.
    pub(super) fn resolve_member_target(
        &mut self,
        body: FuncBody<'db>,
        path: MemberPath<'db>,
    ) -> MemberTarget<'db> {
        let mut projections = Vec::with_capacity(path.fields.len());
        let mut excluded = false;
        for field in &path.fields {
            match self.requested_members.remove(&(body, *field)) {
                Some(MemberSelection::Field(projection)) => projections.push(projection),
                Some(MemberSelection::ReferenceOrStaged) => excluded = true,
                _ => {}
            }
        }
        if excluded {
            return MemberTarget::Outside;
        }
        let root = path.root;
        if let Some(
            binder @ (hir_nameres::Resolution::Local(_) | hir_nameres::Resolution::Param(_)),
        ) = self.expr_resolutions.get(&(body, root))
        {
            if projections.len() == path.fields.len() {
                return MemberTarget::Binder {
                    root,
                    binder: binder.clone(),
                    projections,
                };
            }
            if path
                .fields
                .iter()
                .any(|&id| self.expr_is_poisoned(body, id))
            {
                return MemberTarget::Diagnosed;
            }
        }
        if projections.len() == path.fields.len()
            && matches!(
                body.exprs(self.db)[root].kind,
                ExprKind::Call { .. } | ExprKind::DotCtor { .. } | ExprKind::If { .. }
            )
        {
            return MemberTarget::Temporary;
        }
        MemberTarget::Outside
    }

    pub(super) fn record_member_write(
        &mut self,
        body: FuncBody<'db>,
        target: Id<Expr<'db>>,
        place: MemberTarget<'db>,
        rhs: Id<Expr<'db>>,
        old_leaf: Option<Id<Expr<'db>>>,
    ) {
        let (expected, actual) = match place {
            MemberTarget::Binder {
                root,
                binder,
                projections,
            } => {
                let value = match old_leaf {
                    Some(old_leaf) => MemberWriteValue::Compound {
                        operator: rhs,
                        old_leaf,
                    },
                    None => MemberWriteValue::Plain(rhs),
                };
                self.member_writes.push(MemberWrite {
                    body,
                    target,
                    root,
                    binder,
                    projections,
                    value,
                });
                return;
            }
            MemberTarget::Diagnosed => return,
            MemberTarget::Temporary => (
                "a struct field rooted at a local or parameter",
                "a temporary struct value",
            ),
            MemberTarget::Outside => (
                "struct field of a contract storage variable",
                "non-storage struct field assignment",
            ),
        };
        self.emit_expr_error(
            body,
            target,
            TypeckDiagnostic::Mismatch {
                span: self.expr_label_span(body, target),
                expected: expected.to_owned(),
                actual: actual.to_owned(),
            },
        );
    }
}
