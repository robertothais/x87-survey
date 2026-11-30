use crate::cases::{Case, Op};
use crate::result::{C2, Observation};
use core::arch::asm;
use softfpu::Extended;

pub fn execute(case: Case) -> Observation {
    let x = case.x.to_bytes();
    let y = case.y.to_bytes();
    let control = case.control_word();
    let mut previous = [0u8; 108];
    let mut state = [0u8; 108];

    macro_rules! execute_opcode {
        ($opcode:literal) => {{
            // FNSAVE also resets the x87, giving each case an empty stack
            // and clear status. The second save captures ST(0)..ST(7) in
            // logical order before any store/pop can affect the status.
            unsafe {
                asm!(
                    "fnsave [{previous}]", "fldcw [{control}]",
                    "fld tbyte ptr [{y}]", "fld tbyte ptr [{x}]", $opcode,
                    "fnsave [{state}]", "frstor [{previous}]",
                    previous = in(reg) previous.as_mut_ptr(),
                    control = in(reg) &control, x = in(reg) x.as_ptr(),
                    y = in(reg) y.as_ptr(), state = in(reg) state.as_mut_ptr(),
                    options(nostack, preserves_flags),
                );
            }
        }};
    }
    match case.op {
        Op::Fsin => execute_opcode!("fsin"),
        Op::Fcos => execute_opcode!("fcos"),
        Op::Fsincos => execute_opcode!("fsincos"),
        Op::Fptan => execute_opcode!("fptan"),
        Op::Fpatan => execute_opcode!("fpatan"),
        Op::F2xm1 => execute_opcode!("f2xm1"),
        Op::Fyl2x => execute_opcode!("fyl2x"),
        Op::Fyl2xp1 => execute_opcode!("fyl2xp1"),
    }
    let status = u16::from_le_bytes([state[4], state[5]]);
    let pushed = matches!(case.op, Op::Fsincos | Op::Fptan) && status & C2 == 0;
    Observation {
        first: Extended::from_bytes(state[28..38].try_into().unwrap()),
        second: pushed.then(|| Extended::from_bytes(state[38..48].try_into().unwrap())),
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cases::{OPS, generate};

    #[test]
    fn zero_and_one_have_exact_stack_results_for_all_opcodes() {
        let z = Extended::zero(false);
        let one = Extended::from_i64(1);
        for op in OPS {
            let mut c = Case {
                op,
                x: z,
                y: one,
                ..generate(42, 0)
            };
            let expected = match op {
                Op::Fsin | Op::F2xm1 => (z, None, 6),
                Op::Fcos => (one, None, 6),
                Op::Fsincos | Op::Fptan => (one, Some(z), 5),
                Op::Fyl2xp1 => (z, None, 7),
                Op::Fyl2x | Op::Fpatan => {
                    c.x = one;
                    c.y = z;
                    (z, None, 7)
                }
            };
            let r = execute(c);
            assert_eq!(
                (r.first, r.second, (r.status >> 11) & 7),
                expected,
                "{op:?}"
            );
            assert_eq!(r.status & 0x3f, 0, "{op:?}");
        }
    }
}
