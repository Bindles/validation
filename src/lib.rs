//! Declarative schema validation with messages shaped like the Ruby
//! [`dry-validation`](https://dry-rb.org/gems/dry-validation/) gem.
//!
//! A [`Schema`] describes a JSON object: each field has a type, an optional
//! requirement, and constraints. [`Schema::validate`] checks a
//! [`serde_json::Value`] and returns every [`FieldError`] it finds with a stable
//! path, code and message. Nested objects and arrays are supported.
//!
//! A wrong type produces one `type` error and skips later constraints for that
//! field. `null` is decided before `one_of`: non-nullable fields reject it with
//! `type`, and nullable fields accept it without testing `one_of`.
//!
//! ```
//! use serde_json::json;
//! use validation::{Field, Schema};
//!
//! let schema = Schema::object()
//!     .field("name", Field::string().required().min_len(2))
//!     .field("age", Field::integer().min(18.0).max(120.0))
//!     .field("role", Field::string().one_of(vec![json!("admin"), json!("user")]));
//!
//! assert!(schema.validate(&json!({"name": "Ada", "age": 36, "role": "admin"})).is_ok());
//!
//! let errors = schema
//!     .validate(&json!({"name": "A", "age": 12.5, "role": "guest"}))
//!     .unwrap_err();
//! assert_eq!(errors.len(), 3);
//! assert_eq!(errors.errors()[0].path, "name");
//! assert_eq!(errors.errors()[0].code, "min_length");
//! assert_eq!(errors.errors()[1].path, "age");
//! assert_eq!(errors.errors()[1].code, "type");
//! assert_eq!(errors.errors()[2].path, "role");
//! assert_eq!(errors.errors()[2].code, "one_of");
//! ```
//!
//! # Limits
//!
//! - Schemas validate JSON values only: object, array, string, integer, number,
//!   boolean and `any` fields. There are no custom validator closures, unions,
//!   regular expressions or date/time rules.
//! - String and array lengths count Unicode scalar values (`chars().count()`),
//!   not bytes. `min`/`max` compare numeric values as `f64`.
//! - Unknown fields are allowed by default; call [`Schema::deny_unknown_fields`]
//!   to reject them.
//! - Validation is synchronous and allocation-light; it never panics on input.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use serde_json::{Map, Value};

/// One validation failure with its location, stable code and human message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError {
    /// Dot/bracket path to the value. Root errors use an empty path.
    pub path: String,
    /// Stable machine-readable code such as `"required"` or `"min_length"`.
    pub code: &'static str,
    /// Human-readable message for this failure.
    pub message: String,
}

/// All failures collected from one validation run.
#[derive(Debug, Clone, PartialEq, Eq, Default, thiserror::Error)]
#[error("{}", self.messages().join("; "))]
pub struct ValidationErrors {
    errors: Vec<FieldError>,
}

impl ValidationErrors {
    /// Errors in detection order.
    pub fn errors(&self) -> &[FieldError] {
        &self.errors
    }

    /// Number of errors.
    pub fn len(&self) -> usize {
        self.errors.len()
    }

    /// Whether there are no errors.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Errors whose path equals `path`, in detection order.
    pub fn for_path(&self, path: &str) -> Vec<&FieldError> {
        self.errors
            .iter()
            .filter(|error| error.path == path)
            .collect()
    }

    /// Messages in detection order: `"path: message"` or just `"message"` for
    /// root errors (empty path).
    pub fn messages(&self) -> Vec<String> {
        self.errors
            .iter()
            .map(|error| {
                if error.path.is_empty() {
                    error.message.clone()
                } else {
                    format!("{}: {}", error.path, error.message)
                }
            })
            .collect()
    }
}

/// Field and nested-object rules for a JSON object.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    fields: Vec<(String, Field)>,
    deny_unknown_fields: bool,
}

impl Schema {
    /// Create an empty object schema. Unknown fields are allowed.
    pub fn object() -> Self {
        Self::default()
    }

    /// Add a field rule. Fields are validated in the order they are added.
    pub fn field(mut self, name: impl Into<String>, field: Field) -> Self {
        self.fields.push((name.into(), field));
        self
    }

    /// Reject keys that are not declared in this schema.
    pub fn deny_unknown_fields(mut self) -> Self {
        self.deny_unknown_fields = true;
        self
    }

    /// Validate `value` and return all failures.
    pub fn validate(&self, value: &Value) -> Result<(), ValidationErrors> {
        let Some(object) = value.as_object() else {
            return Err(ValidationErrors {
                errors: vec![FieldError {
                    path: String::new(),
                    code: "type",
                    message: "must be an object".to_owned(),
                }],
            });
        };
        let mut errors = Vec::new();
        self.validate_object(object, "", &mut errors);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ValidationErrors { errors })
        }
    }

    /// Convenience method: `true` when `validate` returns `Ok`.
    pub fn is_valid(&self, value: &Value) -> bool {
        self.validate(value).is_ok()
    }

    fn validate_object(
        &self,
        object: &Map<String, Value>,
        prefix: &str,
        errors: &mut Vec<FieldError>,
    ) {
        for (name, field) in &self.fields {
            let path = join_path(prefix, name);
            field.validate(object.get(name), &path, errors);
        }
        if self.deny_unknown_fields {
            for key in object.keys() {
                if !self.fields.iter().any(|(name, _)| name == key) {
                    errors.push(FieldError {
                        path: join_path(prefix, key),
                        code: "unknown_field",
                        message: "is not allowed".to_owned(),
                    });
                }
            }
        }
    }
}

/// Rules for one field.
#[derive(Debug, Clone)]
pub struct Field {
    kind: Kind,
    required: bool,
    nullable: bool,
    min_len: Option<usize>,
    max_len: Option<usize>,
    min: Option<f64>,
    max: Option<f64>,
    one_of: Option<Vec<Value>>,
    non_blank: bool,
}

#[derive(Debug, Clone)]
enum Kind {
    String,
    Integer,
    Number,
    Boolean,
    Array(Box<Field>),
    Object(Schema),
    Any,
}

impl Field {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            required: false,
            nullable: false,
            min_len: None,
            max_len: None,
            min: None,
            max: None,
            one_of: None,
            non_blank: false,
        }
    }

    /// A string field.
    pub fn string() -> Self {
        Self::new(Kind::String)
    }

    /// An integer field (JSON integer; floats are rejected).
    pub fn integer() -> Self {
        Self::new(Kind::Integer)
    }

    /// A number field (JSON integer or float).
    pub fn number() -> Self {
        Self::new(Kind::Number)
    }

    /// A boolean field.
    pub fn boolean() -> Self {
        Self::new(Kind::Boolean)
    }

    /// An array whose elements use `item` rules.
    pub fn array(item: Field) -> Self {
        Self::new(Kind::Array(Box::new(item)))
    }

    /// A nested object using `schema`.
    pub fn object(schema: Schema) -> Self {
        Self::new(Kind::Object(schema))
    }

    /// A field with no type constraint. `null` still needs [`Field::nullable`].
    pub fn any() -> Self {
        Self::new(Kind::Any)
    }

    /// The field must be present. Fields are optional by default.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// The field may be absent.
    pub fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// Allow `null` and skip all other checks when the value is `null`.
    pub fn nullable(mut self) -> Self {
        self.nullable = true;
        self
    }

    /// Minimum string length (characters) or array length (items).
    pub fn min_len(mut self, min: usize) -> Self {
        self.min_len = Some(min);
        self
    }

    /// Maximum string length (characters) or array length (items).
    pub fn max_len(mut self, max: usize) -> Self {
        self.max_len = Some(max);
        self
    }

    /// Minimum numeric value for `integer` and `number` fields.
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }

    /// Maximum numeric value for `integer` and `number` fields.
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }

    /// The value must equal one of `values` (JSON equality).
    ///
    /// `null` is handled before this check: a non-nullable field rejects it
    /// with a `type` error, and a nullable field accepts it without checking
    /// `values`.
    pub fn one_of(mut self, values: Vec<Value>) -> Self {
        self.one_of = Some(values);
        self
    }

    /// For strings: require at least one non-whitespace character.
    pub fn non_blank(mut self) -> Self {
        self.non_blank = true;
        self
    }

    fn validate(&self, value: Option<&Value>, path: &str, errors: &mut Vec<FieldError>) {
        let Some(value) = value else {
            if self.required {
                push_error(errors, path, "required", "is required");
            }
            return;
        };
        if value.is_null() {
            if !self.nullable {
                push_error(errors, path, "type", "must not be null");
            }
            return;
        }

        match &self.kind {
            Kind::String => {
                let Some(text) = value.as_str() else {
                    push_error(errors, path, "type", "must be a string");
                    return;
                };
                let length = text.chars().count();
                if let Some(min) = self.min_len {
                    if length < min {
                        push_error(
                            errors,
                            path,
                            "min_length",
                            format!("must be at least {min} characters"),
                        );
                    }
                }
                if let Some(max) = self.max_len {
                    if length > max {
                        push_error(
                            errors,
                            path,
                            "max_length",
                            format!("must be at most {max} characters"),
                        );
                    }
                }
                if self.non_blank && text.trim().is_empty() {
                    push_error(errors, path, "blank", "must not be blank");
                }
            }
            Kind::Integer => {
                let Some(number) = value.as_i64() else {
                    push_error(errors, path, "type", "must be an integer");
                    return;
                };
                let number = number as f64;
                if let Some(min) = self.min {
                    if number < min {
                        push_error(errors, path, "min", format!("must be >= {min}"));
                    }
                }
                if let Some(max) = self.max {
                    if number > max {
                        push_error(errors, path, "max", format!("must be <= {max}"));
                    }
                }
            }
            Kind::Number => {
                let Some(number) = value.as_f64() else {
                    push_error(errors, path, "type", "must be a number");
                    return;
                };
                if !number.is_finite() {
                    push_error(errors, path, "type", "must be a number");
                    return;
                }
                if let Some(min) = self.min {
                    if number < min {
                        push_error(errors, path, "min", format!("must be >= {min}"));
                    }
                }
                if let Some(max) = self.max {
                    if number > max {
                        push_error(errors, path, "max", format!("must be <= {max}"));
                    }
                }
            }
            Kind::Boolean => {
                if !value.is_boolean() {
                    push_error(errors, path, "type", "must be a boolean");
                    return;
                }
            }
            Kind::Array(item) => {
                let Some(items) = value.as_array() else {
                    push_error(errors, path, "type", "must be an array");
                    return;
                };
                if let Some(min) = self.min_len {
                    if items.len() < min {
                        push_error(
                            errors,
                            path,
                            "min_length",
                            format!("must contain at least {min} items"),
                        );
                    }
                }
                if let Some(max) = self.max_len {
                    if items.len() > max {
                        push_error(
                            errors,
                            path,
                            "max_length",
                            format!("must contain at most {max} items"),
                        );
                    }
                }
                for (index, value) in items.iter().enumerate() {
                    let item_path = format!("{path}[{index}]");
                    item.validate(Some(value), &item_path, errors);
                }
            }
            Kind::Object(schema) => {
                let Some(object) = value.as_object() else {
                    push_error(errors, path, "type", "must be an object");
                    return;
                };
                schema.validate_object(object, path, errors);
            }
            Kind::Any => {}
        }

        if let Some(allowed) = &self.one_of {
            if !allowed.iter().any(|candidate| candidate == value) {
                push_error(errors, path, "one_of", "must be one of the allowed values");
            }
        }
    }
}

fn push_error(
    errors: &mut Vec<FieldError>,
    path: &str,
    code: &'static str,
    message: impl Into<String>,
) {
    errors.push(FieldError {
        path: path.to_owned(),
        code,
        message: message.into(),
    });
}

fn join_path(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}
