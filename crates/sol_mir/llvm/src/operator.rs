//! The built in operators on values (GRAMMAR 5.15, 5.33), as the interpreter has them: a result wider than its
//! type is cut off, and whether it fits is asked first, by [`Unit::overflows`].

use ast::{BinaryOperatorKind as Operator, UnaryOperatorKind};
use inkwell::intrinsics::Intrinsic;
use inkwell::module::Linkage;
use inkwell::values::{BasicValueEnum, FloatValue, FunctionValue, IntValue};
use inkwell::{FloatPredicate, IntPredicate};
use vocab::InternalType;

use crate::{CodegenError, Unit};

/// What the bytes of a value are to an operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Number {
    Signed,
    Unsigned,
    Float,
    Bool,
}

pub(crate) fn number(kind: InternalType) -> Number {
    use InternalType::*;
    match kind {
        I8 | I16 | I32 | I64 | I128 | Int => Number::Signed,
        F32 | F64 => Number::Float,
        Bool => Number::Bool,
        _ => Number::Unsigned,
    }
}

impl<'c> Unit<'c, '_> {
    pub(crate) fn float_of(&mut self, bits: IntValue<'c>) -> Result<FloatValue<'c>, CodegenError> {
        let r#type = match bits.get_type().get_bit_width() {
            32 => self.context.f32_type(),
            _ => self.context.f64_type(),
        };
        Ok(self
            .builder
            .build_bit_cast(bits, r#type, "")?
            .into_float_value())
    }

    pub(crate) fn bits_of(&mut self, float: FloatValue<'c>) -> Result<IntValue<'c>, CodegenError> {
        let r#type = match float.get_type() == self.context.f32_type() {
            true => self.context.i32_type(),
            false => self.context.i64_type(),
        };
        Ok(self
            .builder
            .build_bit_cast(float, r#type, "")?
            .into_int_value())
    }

    /// An `i1` as the byte that a `bool` is.
    pub(crate) fn byte(&mut self, bit: IntValue<'c>) -> Result<IntValue<'c>, CodegenError> {
        Ok(self
            .builder
            .build_int_z_extend(bit, self.context.i8_type(), "")?)
    }

    pub(crate) fn unary(
        &mut self,
        operator: UnaryOperatorKind,
        value: IntValue<'c>,
        number: Number,
    ) -> Result<IntValue<'c>, CodegenError> {
        Ok(match (operator, number) {
            (UnaryOperatorKind::Negative, Number::Float) => {
                let value = self.float_of(value)?;
                let negated = self.builder.build_float_neg(value, "")?;
                self.bits_of(negated)?
            }
            (UnaryOperatorKind::Negative, _) => self.builder.build_int_neg(value, "")?,
            (UnaryOperatorKind::Not, Number::Bool) => {
                let one = value.get_type().const_int(1, false);
                self.builder.build_xor(value, one, "")?
            }
            (UnaryOperatorKind::Not, _) => self.builder.build_not(value, "")?,
        })
    }

    /// `left operator right`, both of `number` (a shift amount may be of another, `amount`).
    pub(crate) fn binary(
        &mut self,
        operator: Operator,
        left: IntValue<'c>,
        right: IntValue<'c>,
        number: Number,
        amount: Number,
    ) -> Result<IntValue<'c>, CodegenError> {
        if number == Number::Float {
            return self.float(operator, left, right);
        }
        if let Some(predicate) = comparison(operator, number) {
            let bit = self.builder.build_int_compare(predicate, left, right, "")?;
            return self.byte(bit);
        }
        let signed = number == Number::Signed;
        Ok(match operator {
            Operator::Add => self.builder.build_int_add(left, right, "")?,
            Operator::Sub => self.builder.build_int_sub(left, right, "")?,
            Operator::Mul => self.builder.build_int_mul(left, right, "")?,
            Operator::Div if signed => self.builder.build_int_signed_div(left, right, "")?,
            Operator::Div => self.builder.build_int_unsigned_div(left, right, "")?,
            Operator::Rem if signed => self.builder.build_int_signed_rem(left, right, "")?,
            Operator::Rem => self.builder.build_int_unsigned_rem(left, right, "")?,
            Operator::And => self.builder.build_and(left, right, "")?,
            Operator::Or => self.builder.build_or(left, right, "")?,
            Operator::Xor => self.builder.build_xor(left, right, "")?,
            Operator::ShiftLeft | Operator::ShiftRight => {
                let width = left.get_type().get_bit_width();
                let amount = self.builder.build_int_cast_sign_flag(
                    right,
                    left.get_type(),
                    amount == Number::Signed,
                    "",
                )?;
                // a shift that is too far is cut off, as in the interpreter
                let most = left.get_type().const_int(u64::from(width - 1), false);
                let amount = self.builder.build_and(amount, most, "")?;
                match operator {
                    Operator::ShiftLeft => self.builder.build_left_shift(left, amount, "")?,
                    _ => self.builder.build_right_shift(left, amount, signed, "")?,
                }
            }
            Operator::Pow => self.power(left, right, signed)?.0,
            _ => return Err(CodegenError::NotSupported("this operator")),
        })
    }

    fn float(
        &mut self,
        operator: Operator,
        left: IntValue<'c>,
        right: IntValue<'c>,
    ) -> Result<IntValue<'c>, CodegenError> {
        let (left, right) = (self.float_of(left)?, self.float_of(right)?);
        let predicate = match operator {
            Operator::Eq => Some(FloatPredicate::OEQ),
            // `NaN` is equal to nothing
            Operator::NotEq => Some(FloatPredicate::UNE),
            Operator::Lesser => Some(FloatPredicate::OLT),
            Operator::Greater => Some(FloatPredicate::OGT),
            Operator::LesserEQ => Some(FloatPredicate::OLE),
            Operator::GreaterEq => Some(FloatPredicate::OGE),
            _ => None,
        };
        if let Some(predicate) = predicate {
            let bit = self
                .builder
                .build_float_compare(predicate, left, right, "")?;
            return self.byte(bit);
        }
        let result = match operator {
            Operator::Add => self.builder.build_float_add(left, right, "")?,
            Operator::Sub => self.builder.build_float_sub(left, right, "")?,
            Operator::Mul => self.builder.build_float_mul(left, right, "")?,
            Operator::Div => self.builder.build_float_div(left, right, "")?,
            Operator::Rem => self.builder.build_float_rem(left, right, "")?,
            Operator::Pow => self.power_of(left, right)?,
            _ => return Err(CodegenError::NotSupported("this operator on floats")),
        };
        self.bits_of(result)
    }

    fn power_of(
        &mut self,
        left: FloatValue<'c>,
        right: FloatValue<'c>,
    ) -> Result<FloatValue<'c>, CodegenError> {
        let intrinsic = Intrinsic::find("llvm.pow")
            .and_then(|it| it.get_declaration(&self.module, &[left.get_type().into()]))
            .ok_or_else(|| CodegenError::Llvm("no intrinsic `llvm.pow`".into()))?;
        let call = self
            .builder
            .build_call(intrinsic, &[left.into(), right.into()], "")?;
        match call.try_as_basic_value().basic() {
            Some(BasicValueEnum::FloatValue(result)) => Ok(result),
            _ => Err(CodegenError::Llvm("a call that gives no float".into())),
        }
    }

    /// The `i1` that says whether `left operator right` is no value of its type, or the shift is too far.
    pub(crate) fn overflows(
        &mut self,
        operator: Operator,
        left: IntValue<'c>,
        right: IntValue<'c>,
        number: Number,
        amount: Number,
    ) -> Result<IntValue<'c>, CodegenError> {
        let signed = number == Number::Signed;
        let r#type = left.get_type();
        let never = self.context.bool_type().const_zero();
        Ok(match operator {
            Operator::Add | Operator::Sub | Operator::Mul => {
                let name = match (operator, signed) {
                    (Operator::Add, true) => "llvm.sadd.with.overflow",
                    (Operator::Add, false) => "llvm.uadd.with.overflow",
                    (Operator::Sub, true) => "llvm.ssub.with.overflow",
                    (Operator::Sub, false) => "llvm.usub.with.overflow",
                    (_, true) => "llvm.smul.with.overflow",
                    (_, false) => "llvm.umul.with.overflow",
                };
                self.checked(name, left, right)?.1
            }
            // only `MIN / -1`; a divisor of zero has its own check, before this one
            Operator::Div | Operator::Rem if signed => {
                let smallest = self.smallest(r#type)?;
                let least = self
                    .builder
                    .build_int_compare(IntPredicate::EQ, left, smallest, "")?;
                let minus = self.builder.build_int_compare(
                    IntPredicate::EQ,
                    right,
                    r#type.const_all_ones(),
                    "",
                )?;
                self.builder.build_and(least, minus, "")?
            }
            Operator::ShiftLeft | Operator::ShiftRight => {
                // a negative amount is a huge one here
                let wide = self.context.i128_type();
                let amount = self.builder.build_int_cast_sign_flag(
                    right,
                    wide,
                    amount == Number::Signed,
                    "",
                )?;
                let width = wide.const_int(u64::from(r#type.get_bit_width()), false);
                self.builder
                    .build_int_compare(IntPredicate::UGE, amount, width, "")?
            }
            Operator::Pow => self.power(left, right, signed)?.1,
            _ => never,
        })
    }

    /// The smallest value of a signed type: only its highest bit.
    pub(crate) fn smallest(
        &mut self,
        r#type: inkwell::types::IntType<'c>,
    ) -> Result<IntValue<'c>, CodegenError> {
        let highest = r#type.const_int(u64::from(r#type.get_bit_width() - 1), false);
        Ok(self
            .builder
            .build_left_shift(r#type.const_int(1, false), highest, "")?)
    }

    /// The integer closest to `float`, towards zero; `NaN` is 0.
    pub(crate) fn saturating_int(
        &mut self,
        float: FloatValue<'c>,
        r#type: inkwell::types::IntType<'c>,
        signed: bool,
    ) -> Result<IntValue<'c>, CodegenError> {
        let name = if signed {
            "llvm.fptosi.sat"
        } else {
            "llvm.fptoui.sat"
        };
        let types = [r#type.into(), float.get_type().into()];
        let intrinsic = Intrinsic::find(name)
            .and_then(|it| it.get_declaration(&self.module, &types))
            .ok_or_else(|| CodegenError::Llvm(format!("no intrinsic `{name}`")))?;
        let call = self.builder.build_call(intrinsic, &[float.into()], "")?;
        match call.try_as_basic_value().basic() {
            Some(BasicValueEnum::IntValue(result)) => Ok(result),
            _ => Err(CodegenError::Llvm("a call that gives no integer".into())),
        }
    }

    /// The result of the intrinsic `name`, cut off, and whether it was.
    fn checked(
        &mut self,
        name: &str,
        left: IntValue<'c>,
        right: IntValue<'c>,
    ) -> Result<(IntValue<'c>, IntValue<'c>), CodegenError> {
        let intrinsic = Intrinsic::find(name)
            .and_then(|it| it.get_declaration(&self.module, &[left.get_type().into()]))
            .ok_or_else(|| CodegenError::Llvm(format!("no intrinsic `{name}`")))?;
        self.pair(intrinsic, left, right)
    }

    /// Calls a function that gives a number and whether it overflowed.
    fn pair(
        &mut self,
        function: FunctionValue<'c>,
        left: IntValue<'c>,
        right: IntValue<'c>,
    ) -> Result<(IntValue<'c>, IntValue<'c>), CodegenError> {
        let call = self
            .builder
            .build_call(function, &[left.into(), right.into()], "")?;
        let Some(BasicValueEnum::StructValue(both)) = call.try_as_basic_value().basic() else {
            return Err(CodegenError::Llvm("a call that gives no pair".into()));
        };
        let result = self.builder.build_extract_value(both, 0, "")?;
        let overflowed = self.builder.build_extract_value(both, 1, "")?;
        Ok((result.into_int_value(), overflowed.into_int_value()))
    }

    /// `base ** exponent`, cut off, and whether it was.
    fn power(
        &mut self,
        base: IntValue<'c>,
        exponent: IntValue<'c>,
        signed: bool,
    ) -> Result<(IntValue<'c>, IntValue<'c>), CodegenError> {
        let exponent =
            self.builder
                .build_int_cast_sign_flag(exponent, self.context.i128_type(), false, "")?;
        let function = self.power_function(base.get_type(), signed)?;
        self.pair(function, base, exponent)
    }

    /// The function that multiplies by squaring, written once for each type.
    fn power_function(
        &mut self,
        r#type: inkwell::types::IntType<'c>,
        signed: bool,
    ) -> Result<FunctionValue<'c>, CodegenError> {
        let sign = if signed { 's' } else { 'u' };
        let name = format!("runtime.pow.{sign}{}", r#type.get_bit_width());
        if let Some(function) = self.module.get_function(&name) {
            return Ok(function);
        }
        let multiply = match signed {
            true => "llvm.smul.with.overflow",
            false => "llvm.umul.with.overflow",
        };
        let (i1, i128) = (self.context.bool_type(), self.context.i128_type());
        let pair = self.context.struct_type(&[r#type.into(), i1.into()], false);
        let signature =
            inkwell::types::BasicType::fn_type(&pair, &[r#type.into(), i128.into()], false);
        let function = self
            .module
            .add_function(&name, signature, Some(Linkage::Internal));
        self.never_unwinds(function);
        let back = self.builder.get_insert_block();
        let [entry, head, odd, halve, square, done] =
            ["entry", "head", "odd", "halve", "square", "done"]
                .map(|block| self.context.append_basic_block(function, block));

        self.builder.position_at_end(entry);
        let result = self.builder.build_alloca(r#type, "result")?;
        let base = self.builder.build_alloca(r#type, "base")?;
        let left = self.builder.build_alloca(i128, "left")?;
        let overflowed = self.builder.build_alloca(i1, "overflowed")?;
        self.builder
            .build_store(result, r#type.const_int(1, false))?;
        let [first, second] = [0, 1].map(|index| function.get_nth_param(index));
        let (Some(first), Some(second)) = (first, second) else {
            return Err(CodegenError::Llvm("a power without parameters".into()));
        };
        self.builder.build_store(base, first)?;
        self.builder.build_store(left, second)?;
        self.builder.build_store(overflowed, i1.const_zero())?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(head);
        let exponent = self.builder.build_load(i128, left, "")?.into_int_value();
        let more =
            self.builder
                .build_int_compare(IntPredicate::NE, exponent, i128.const_zero(), "")?;
        self.builder.build_conditional_branch(more, odd, done)?;

        self.builder.position_at_end(odd);
        let low = self.builder.build_int_truncate(exponent, i1, "")?;
        let multiplied = self.context.append_basic_block(function, "multiply");
        self.builder
            .build_conditional_branch(low, multiplied, halve)?;
        self.builder.position_at_end(multiplied);
        self.multiply_into(multiply, result, base, overflowed, r#type)?;
        self.builder.build_unconditional_branch(halve)?;

        self.builder.position_at_end(halve);
        let half = self
            .builder
            .build_right_shift(exponent, i128.const_int(1, false), false, "")?;
        self.builder.build_store(left, half)?;
        let again =
            self.builder
                .build_int_compare(IntPredicate::NE, half, i128.const_zero(), "")?;
        // the base is only squared when the result still needs it
        self.builder.build_conditional_branch(again, square, done)?;
        self.builder.position_at_end(square);
        self.multiply_into(multiply, base, base, overflowed, r#type)?;
        self.builder.build_unconditional_branch(head)?;

        self.builder.position_at_end(done);
        let result = self.builder.build_load(r#type, result, "")?;
        let overflowed = self.builder.build_load(i1, overflowed, "")?;
        let both = self
            .builder
            .build_insert_value(pair.get_undef(), result, 0, "")?;
        let both = self.builder.build_insert_value(both, overflowed, 1, "")?;
        self.builder.build_return(Some(&both))?;
        if let Some(back) = back {
            self.builder.position_at_end(back);
        }
        Ok(function)
    }

    /// `*into *= *by`, noting in `overflowed` when the product was cut off.
    fn multiply_into(
        &mut self,
        multiply: &str,
        into: inkwell::values::PointerValue<'c>,
        by: inkwell::values::PointerValue<'c>,
        overflowed: inkwell::values::PointerValue<'c>,
        r#type: inkwell::types::IntType<'c>,
    ) -> Result<(), CodegenError> {
        let left = self.builder.build_load(r#type, into, "")?.into_int_value();
        let right = self.builder.build_load(r#type, by, "")?.into_int_value();
        let (product, cut) = self.checked(multiply, left, right)?;
        self.builder.build_store(into, product)?;
        let i1 = self.context.bool_type();
        let before = self
            .builder
            .build_load(i1, overflowed, "")?
            .into_int_value();
        let after = self.builder.build_or(before, cut, "")?;
        self.builder.build_store(overflowed, after)?;
        Ok(())
    }
}

fn comparison(operator: Operator, number: Number) -> Option<IntPredicate> {
    use IntPredicate::*;
    let signed = number == Number::Signed;
    Some(match operator {
        Operator::Eq => EQ,
        Operator::NotEq => NE,
        Operator::Lesser if signed => SLT,
        Operator::Lesser => ULT,
        Operator::Greater if signed => SGT,
        Operator::Greater => UGT,
        Operator::LesserEQ if signed => SLE,
        Operator::LesserEQ => ULE,
        Operator::GreaterEq if signed => SGE,
        Operator::GreaterEq => UGE,
        _ => return None,
    })
}
