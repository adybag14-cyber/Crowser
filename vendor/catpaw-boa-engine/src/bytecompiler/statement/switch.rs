use crate::{
    bytecompiler::{ByteCompiler, ToJsString},
    vm::{Constant, opcode::LiteralCases},
};
use boa_ast::statement::Switch;
use boa_ast::{Expression, expression::literal::LiteralKind};

impl ByteCompiler<'_> {
    /// Do not reorder computed case expressions. Avoid allocating sparse
    /// arrays for a few widely separated integer cases.
    fn literal_cases(switch: &Switch) -> Option<LiteralCases> {
        let count = switch.cases().len();
        if !(6..=4096).contains(&count) || cfg!(any(feature = "trace", feature = "fuzz")) {
            return None;
        }
        let mut low = i32::MAX;
        let mut high = i32::MIN;
        let mut integers = 0;
        for case in switch.cases() {
            let Some(expr) = case.condition() else {
                continue;
            };
            let Expression::Literal(lit) = expr.flatten() else {
                return None;
            };
            match lit.kind() {
                LiteralKind::String(_) => {}
                LiteralKind::Int(key) => {
                    low = low.min(*key);
                    high = high.max(*key);
                    integers += 1;
                }
                _ => return None,
            }
        }
        if integers == 0 {
            return Some(LiteralCases::new(0, 0));
        }
        let width = usize::try_from(i64::from(high) - i64::from(low) + 1).ok()?;
        (width <= integers * 3).then(|| LiteralCases::new(low, width))
    }

    /// Compile a [`Switch`] `boa_ast` node
    pub(crate) fn compile_switch(&mut self, switch: &Switch, use_expr: bool) {
        let value = self.register_allocator.alloc();
        self.compile_expr(switch.val(), &value);
        let outer_scope = self.push_declarative_scope(switch.scope());

        self.block_declaration_instantiation(switch);

        let start_address = self.next_opcode_location();
        self.push_switch_control_info(None, start_address, use_expr);

        if let Some(mut table) = Self::literal_cases(switch) {
            let index = self.constants.len();
            // Reserve the constant index before nested bodies add constants.
            self.constants
                .push(Constant::Cases(Box::new(LiteralCases::new(0, 0))));
            self.bytecode
                .emit_switch_literal(value.variable(), (index as u32).into());
            self.register_allocator.dealloc(value);
            for case in switch.cases() {
                let here = self.next_opcode_location().as_u32();
                match case.condition() {
                    None => table.fallback = here,
                    Some(cond) => {
                        let Expression::Literal(lit) = cond.flatten() else {
                            unreachable!()
                        };
                        match lit.kind() {
                            LiteralKind::Int(number) => {
                                let entry = &mut table.integers[(*number - table.start) as usize];
                                if *entry == u32::MAX {
                                    *entry = here;
                                }
                            }
                            LiteralKind::String(name) => {
                                table
                                    .strings
                                    .entry(name.to_js_string(self.interner()))
                                    .or_insert(here);
                            }
                            _ => unreachable!(),
                        }
                    }
                }
                self.compile_statement_list(case.body(), use_expr, true);
            }
            if table.fallback == u32::MAX {
                table.fallback = self.next_opcode_location().as_u32();
            }
            self.constants[index] = Constant::Cases(Box::new(table));
            self.pop_switch_control_info();
            self.pop_declarative_scope(outer_scope);
            return;
        }
        let mut labels = Vec::with_capacity(switch.cases().len());

        let condition = self.register_allocator.alloc();

        for case in switch.cases() {
            // If it does not have a condition it is the default case.
            let label = if let Some(cond) = case.condition() {
                self.compile_expr(cond, &condition);
                self.case(&value, &condition)
            } else {
                Self::DUMMY_LABEL
            };

            labels.push(label);
        }

        self.register_allocator.dealloc(condition);
        self.register_allocator.dealloc(value);

        let default_label = self.jump();
        let mut default_label_set = false;

        for (label, case) in labels.into_iter().zip(switch.cases()) {
            // Check if it's the default case.
            let label = if label == Self::DUMMY_LABEL {
                default_label_set = true;
                default_label
            } else {
                label
            };
            self.patch_jump(label);

            self.compile_statement_list(case.body(), use_expr, true);
        }

        if !default_label_set {
            self.patch_jump(default_label);
        }

        self.pop_switch_control_info();
        self.pop_declarative_scope(outer_scope);
    }
}
