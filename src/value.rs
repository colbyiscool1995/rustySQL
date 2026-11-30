use std::cmp::Ordering;

#[derive(Debug, PartialEq, Clone)]
pub enum Value {
    Null,
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
}

impl Value {
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Integer(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::String(s) => !s.is_empty(),
            Value::Boolean(b) => *b,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "NULL",
            Value::Integer(_) => "INTEGER",
            Value::Float(_) => "FLOAT",
            Value::String(_) => "STRING",
            Value::Boolean(_) => "BOOLEAN",
        }
    }

    pub fn display(&self) -> String {
        match self {
            Value::Null => "NULL".to_string(),
            Value::Integer(i) => i.to_string(),
            Value::Float(f) => f.to_string(),
            Value::String(s) => s.clone(),
            Value::Boolean(b) => b.to_string(),
        }
    }
}

fn cmp_f_to_i(a: f64, b: i64) -> Ordering {
    let b_as_f = b as f64;
    a.partial_cmp(&b_as_f).unwrap_or(Ordering::Equal)
}

pub fn compare_values(a: &Value, b: &Value) -> Result<Ordering, String> {
    match (a, b) {
        (Value::Null, Value::Null) => Ok(Ordering::Equal),
        (Value::Null, _) => Ok(Ordering::Less),
        (_, Value::Null) => Ok(Ordering::Greater),
        (Value::Integer(ai), Value::Integer(bi)) => Ok(ai.cmp(bi)),
        (Value::Float(af), Value::Float(bf)) => Ok(af.partial_cmp(bf).unwrap_or(Ordering::Equal)),
        (Value::String(astring), Value::String(bstring)) => Ok(astring.cmp(bstring)),
        (Value::Boolean(abool), Value::Boolean(bbool)) => Ok(abool.cmp(bbool)),
        (Value::Integer(ai), Value::Float(bf)) => Ok(cmp_f_to_i(*bf, *ai).reverse()),
        (Value::Float(af), Value::Integer(bi)) => Ok(cmp_f_to_i(*af, *bi)),
        _ => Err(format!(
            "Cannot compare values of different types: {} and {}",
            a.type_name(),
            b.type_name()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_and_float_compare_across_types() {
        assert_eq!(
            compare_values(&Value::Integer(1), &Value::Float(1.0)),
            Ok(Ordering::Equal)
        );
        assert_eq!(
            compare_values(&Value::Integer(2), &Value::Float(1.5)),
            Ok(Ordering::Greater)
        );
        assert_eq!(
            compare_values(&Value::Float(0.5), &Value::Integer(1)),
            Ok(Ordering::Less)
        );
    }

    #[test]
    fn mixed_types_are_errors() {
        assert!(compare_values(&Value::Integer(1), &Value::String("1".into())).is_err());
        assert!(compare_values(&Value::Boolean(true), &Value::Integer(1)).is_err());
    }

    #[test]
    fn string_comparison_is_lexicographic() {
        assert_eq!(
            compare_values(
                &Value::String("apple".into()),
                &Value::String("banana".into())
            ),
            Ok(Ordering::Less)
        );
    }

    #[test]
    fn truthiness() {
        assert!(!Value::Null.truthy());
        assert!(!Value::Integer(0).truthy());
        assert!(Value::Integer(-1).truthy());
        assert!(!Value::Boolean(false).truthy());
        assert!(!Value::String(String::new()).truthy());
    }

    #[test]
    fn display_forms() {
        assert_eq!(Value::String("hi".into()).display(), "hi"); // no quotes
        assert_eq!(Value::Null.display(), "NULL");
    }
}
