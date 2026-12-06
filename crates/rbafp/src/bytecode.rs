//! Straight-line AP2 actions used by the installed animation corpus (K98/K121).

use crate::EvalError;

#[derive(Debug, PartialEq)]
pub enum Action {
    SetPlaying(bool),
    AepPlaying(bool),
    DeepPlaying(bool),
    Goto {
        label: String,
        deep: bool,
    },
    ChildGoto {
        depth: u16,
        frame: i32,
        playing: bool,
    },
    ChildMember {
        depth: u16,
        name: String,
        value: i32,
    },
    SetFrameProperty(i32),
    RectMask([f32; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Value<'a> {
    Int(i32),
    Number(f32),
    This,
    Name(u16),
    String(&'a str),
    Aeplib,
    Child(u16),
    Undefined,
}

fn take<const SIZE: usize>(input: &mut &[u8]) -> Result<[u8; SIZE], EvalError> {
    let (value, rest) = input
        .split_first_chunk::<SIZE>()
        .ok_or_else(|| EvalError::DataError("truncated AP2 action".into()))?;
    *input = rest;
    Ok(*value)
}

fn operand<'a>(
    input: &mut &[u8],
    constants: &'a [String],
    registers: &[Value<'a>],
) -> Result<Value<'a>, EvalError> {
    let [kind] = take(input)?;
    Ok(match kind {
        0 => Value::Int(0),
        1 => Value::Number(f32::from_be_bytes(take(input)?)),
        4 => registers
            .get(usize::from(take::<1>(input)?[0]))
            .copied()
            .unwrap_or(Value::Undefined),
        7 => Value::Int(i32::from_be_bytes(take(input)?)),
        8 | 9 => {
            let index = if kind == 8 {
                u16::from(take::<1>(input)?[0])
            } else {
                u16::from_be_bytes(take(input)?)
            };
            Value::String(
                constants.get(usize::from(index)).ok_or_else(|| {
                    EvalError::DataError(format!("missing action constant {index}"))
                })?,
            )
        }
        0x0c => Value::This,
        0x13 | 0x16 | 0x19 | 0x27 => {
            let base = match kind {
                0x13 => 0x300,
                0x16 => 0x400,
                0x19 => 0x200,
                _ => 0x800,
            };
            Value::Name(base + u16::from(take::<1>(input)?[0]))
        }
        _ => {
            return Err(EvalError::DataError(format!(
                "unsupported PUSH type {kind:#x}"
            )))
        }
    })
}

fn numeric(value: &Value<'_>) -> Result<f32, EvalError> {
    match value {
        Value::Int(number) => Ok(*number as f32),
        Value::Number(number) if number.is_finite() => Ok(*number),
        _ => Err(EvalError::DataError(
            "expected finite mask coordinate".into(),
        )),
    }
}

fn call(stack: &mut Vec<Value<'_>>) -> Result<Option<Action>, EvalError> {
    let (Some(Value::Name(method)), Some(receiver), Some(Value::Int(count))) =
        (stack.pop(), stack.pop(), stack.pop())
    else {
        return Err(EvalError::BytecodeUnsupported(
            "CALL_METHOD receiver or argument count",
        ));
    };
    let start = usize::try_from(count)
        .ok()
        .and_then(|count| stack.len().checked_sub(count))
        .ok_or_else(|| EvalError::DataError("invalid CALL_METHOD argument count".into()))?;
    let args = &stack[start..];
    let action = match (receiver, method, args) {
        (Value::Aeplib, _, _) => Some(aep_call(method, args)?),
        (Value::Child(depth), 0x442 | 0x443, [Value::Int(frame)]) => Some(Action::ChildGoto {
            depth,
            frame: *frame,
            playing: method == 0x442,
        }),
        (Value::Undefined, 0x442 | 0x443, [Value::Int(_)]) => None,
        _ => return Err(EvalError::BytecodeUnsupported("CALL_METHOD target")),
    };
    stack.truncate(start);
    stack.push(Value::Undefined);
    Ok(action)
}

fn aep_call(method: u16, args: &[Value<'_>]) -> Result<Action, EvalError> {
    Ok(match (method, args) {
        (0x440 | 0x441, [Value::This]) => Action::AepPlaying(method == 0x441),
        (0x813 | 0x814, [Value::This]) => Action::DeepPlaying(method == 0x813),
        (0x442 | 0x815, [label, Value::This]) => {
            let label = match label {
                Value::Name(0x20e) => "normal",
                Value::String(label) => label,
                _ => return Err(EvalError::BytecodeUnsupported("goto label type")),
            };
            Action::Goto {
                label: label.to_string(),
                deep: method == 0x815,
            }
        }
        (0x836, [Value::Int(frame), Value::This]) => Action::SetFrameProperty(*frame),
        (0x833, [bottom, top, right, left, Value::This]) => Action::RectMask([
            numeric(left)?,
            numeric(right)?,
            numeric(top)?,
            numeric(bottom)?,
        ]),
        _ => {
            return Err(EvalError::DataError(format!(
                "unsupported aeplib call {method:#x}/{}",
                args.len()
            )))
        }
    })
}

pub fn decode(hex: &str, constants: &[String]) -> Result<Vec<Action>, EvalError> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return Err(EvalError::DataError("invalid bytecode hex".into()));
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&hex[index..index + 2], 16)
                .map_err(|_| EvalError::DataError("invalid bytecode hex".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut input = bytes.as_slice();
    let pool_size = match take(&mut input)? {
        [0xff, 0] => 0,
        [0xff, 1] => {
            let count = usize::from(u16::from_le_bytes(take(&mut input)?));
            input = input
                .get(count * 2..)
                .ok_or_else(|| EvalError::DataError("truncated constant pool".into()))?;
            count
        }
        _ => return Err(EvalError::BytecodeUnsupported("action header")),
    };
    if pool_size != constants.len() {
        return Err(EvalError::DataError(
            "action constant count mismatch".into(),
        ));
    }
    let mut stack = Vec::new();
    let mut registers = Vec::new();
    let mut actions = Vec::new();
    loop {
        let [opcode] = take(&mut input)?;
        match opcode {
            0 => return Ok(actions),
            3 | 4 => actions.push(Action::SetPlaying(opcode == 3)),
            0x0d => {
                stack
                    .pop()
                    .ok_or_else(|| EvalError::DataError("POP with empty stack".into()))?;
            }
            0x0e => {
                if stack.pop() != Some(Value::Name(0x390)) {
                    return Err(EvalError::BytecodeUnsupported("GET_VARIABLE target"));
                }
                stack.push(Value::Aeplib);
            }
            0x1e => {
                let (Some(Value::Name(0x465)), Some(Value::Int(1)), Some(Value::Int(depth))) =
                    (stack.pop(), stack.pop(), stack.pop())
                else {
                    return Err(EvalError::BytecodeUnsupported(
                        "CALL_FUNCTION target or arguments",
                    ));
                };
                // 0x10029ac0 adds 0x4000 to the script operand before display-list lookup.
                let child = depth
                    .checked_add(0x4000)
                    .and_then(|d| u16::try_from(d).ok());
                stack.push(child.map_or(Value::Undefined, Value::Child));
            }
            0x2f => match (stack.pop(), stack.pop(), stack.pop()) {
                (Some(Value::Int(value)), Some(Value::String(name)), Some(Value::Child(depth))) => {
                    actions.push(Action::ChildMember {
                        depth,
                        name: name.into(),
                        value,
                    })
                }
                (Some(Value::Int(_)), Some(Value::String(_)), Some(Value::Undefined)) => {}
                _ => return Err(EvalError::BytecodeUnsupported("SET_MEMBER target or value")),
            },
            0x32 => actions.extend(call(&mut stack)?),
            0x3f => {
                // Each destination receives the same top value, without popping (0x1006a3af).
                let [count] = take(&mut input)?;
                for _ in 0..count {
                    let index = usize::from(take::<1>(&mut input)?[0]);
                    let value = stack.last().ok_or_else(|| {
                        EvalError::DataError("STORE_REGISTER with empty stack".into())
                    })?;
                    if registers.len() <= index {
                        registers.resize(index + 1, Value::Undefined);
                    }
                    registers[index] = *value;
                }
            }
            0x43 => {
                let [count] = take(&mut input)?;
                for _ in 0..count {
                    stack.push(operand(&mut input, constants, &registers)?);
                }
            }
            _ => return Err(EvalError::UnsupportedOpcode(opcode)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_list_copies_the_stack_top_without_consuming_it() {
        let constants = vec!["phase".to_owned()];
        let script = concat!(
            "ff0101000000",
            "430307ffffc009070000000116651e", // Look up timeline depth 9.
            "3f0203070d",                     // Save in registers 3 and 7, then discard stack top.
            "430504030800070000001104070800", // Write two fields via separate references.
            "430107000000192f2f00",
        );
        assert_eq!(
            decode(script, &constants).unwrap(),
            vec![
                Action::ChildMember {
                    depth: 9,
                    name: "phase".into(),
                    value: 25
                },
                Action::ChildMember {
                    depth: 9,
                    name: "phase".into(),
                    value: 17
                },
            ]
        );
        for invalid in ["ff003f010300", "ff0043010400", "ff001e00", "ff002f00"] {
            assert!(decode(invalid, &[]).is_err());
        }
    }
}
