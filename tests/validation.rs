use serde_json::json;
use validation::{Field, Schema, ValidationErrors};

fn codes(errors: &ValidationErrors) -> Vec<(&str, &str)> {
    errors
        .errors()
        .iter()
        .map(|error| (error.path.as_str(), error.code))
        .collect()
}

#[test]
fn required_and_optional_fields() {
    let schema = Schema::object()
        .field("name", Field::string().required())
        .field("nick", Field::string());

    let errors = schema.validate(&json!({})).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors.errors()[0].path, "name");
    assert_eq!(errors.errors()[0].code, "required");
    assert_eq!(errors.errors()[0].message, "is required");

    assert!(schema.validate(&json!({"name": "Ada"})).is_ok());
    assert!(schema.validate(&json!({"name": "Ada", "nick": 7})).is_err());
    assert_eq!(
        schema
            .validate(&json!({"name": "Ada", "nick": 7}))
            .unwrap_err()
            .errors()[0]
            .path,
        "nick"
    );
}

#[test]
fn null_needs_nullable_even_for_any() {
    let nullable = Schema::object().field("value", Field::string().nullable().required());
    assert!(nullable.validate(&json!({"value": null})).is_ok());

    let non_nullable = Schema::object().field("value", Field::string().required());
    let errors = non_nullable.validate(&json!({"value": null})).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors.errors()[0].code, "type");
    assert_eq!(errors.errors()[0].message, "must not be null");

    let any = Schema::object().field("value", Field::any().required());
    let errors = any.validate(&json!({"value": null})).unwrap_err();
    assert_eq!(errors.errors()[0].code, "type");
    assert_eq!(errors.errors()[0].message, "must not be null");
    assert!(any.validate(&json!({"value": [1, 2]})).is_ok());

    let any_nullable = Schema::object().field("value", Field::any().nullable());
    assert!(any_nullable.validate(&json!({"value": null})).is_ok());

    // A nullable value skips all other checks, including one_of.
    let nullable_one_of = Schema::object().field(
        "role",
        Field::string().nullable().one_of(vec![json!("admin")]),
    );
    assert!(nullable_one_of.validate(&json!({"role": null})).is_ok());
}

#[test]
fn string_constraints_and_unicode_length() {
    let schema = Schema::object().field(
        "name",
        Field::string().required().min_len(2).max_len(4).non_blank(),
    );

    for value in &["Ada", "éé", "abcd", "a b"] {
        assert!(
            schema.validate(&json!({"name": value})).is_ok(),
            "value {value}"
        );
    }

    let wrong_type = schema.validate(&json!({"name": 42})).unwrap_err();
    assert_eq!(wrong_type.errors()[0].code, "type");
    assert_eq!(wrong_type.errors()[0].message, "must be a string");

    let short = schema.validate(&json!({"name": "A"})).unwrap_err();
    assert_eq!(short.errors()[0].code, "min_length");
    assert_eq!(short.errors()[0].message, "must be at least 2 characters");

    let long = schema.validate(&json!({"name": "abcde"})).unwrap_err();
    assert_eq!(long.errors()[0].code, "max_length");
    assert_eq!(long.errors()[0].message, "must be at most 4 characters");

    let unicode_short = schema.validate(&json!({"name": "é"})).unwrap_err();
    assert_eq!(unicode_short.errors()[0].code, "min_length");

    // Bytes are 4 for "éé" but characters are 2; it passes min_len(2).
    assert_eq!("éé".len(), 4);
    assert_eq!("éé".chars().count(), 2);

    let blank = schema.validate(&json!({"name": "   "})).unwrap_err();
    assert_eq!(blank.errors()[0].code, "blank");
    assert_eq!(blank.errors()[0].message, "must not be blank");

    // Constraints run in order: min_length, max_length, blank.
    let schema2 = Schema::object().field("value", Field::string().min_len(3).non_blank());
    let errors = schema2.validate(&json!({"value": " "})).unwrap_err();
    assert_eq!(
        codes(&errors),
        vec![("value", "min_length"), ("value", "blank")]
    );
}

#[test]
fn integer_and_number_types() {
    let integer = Schema::object().field("count", Field::integer().required());
    for value in &[json!(-5), json!(0), json!(42), json!(i64::MAX)] {
        assert!(
            integer.validate(&json!({"count": value})).is_ok(),
            "value {value}"
        );
    }
    for value in &[
        json!(1.5),
        json!(1.0),
        json!("1"),
        json!(true),
        json!(u64::MAX),
    ] {
        let errors = integer.validate(&json!({"count": value})).unwrap_err();
        assert_eq!(errors.errors()[0].code, "type", "value {value}");
        assert_eq!(errors.errors()[0].message, "must be an integer");
    }

    let number = Schema::object().field("score", Field::number().required());
    for value in &[json!(-1), json!(0), json!(1.5)] {
        assert!(
            number.validate(&json!({"score": value})).is_ok(),
            "value {value}"
        );
    }
    for value in &[json!("1.5"), json!(true)] {
        let errors = number.validate(&json!({"score": value})).unwrap_err();
        assert_eq!(errors.errors()[0].code, "type", "value {value}");
        assert_eq!(errors.errors()[0].message, "must be a number");
    }
    let null = number.validate(&json!({"score": null})).unwrap_err();
    assert_eq!(null.errors()[0].code, "type");
    assert_eq!(null.errors()[0].message, "must not be null");
}

#[test]
fn numeric_bounds_and_messages() {
    let integer = Schema::object().field("age", Field::integer().required().min(18.0).max(120.0));
    assert!(integer.validate(&json!({"age": 18})).is_ok());
    assert!(integer.validate(&json!({"age": 120})).is_ok());

    let low = integer.validate(&json!({"age": 17})).unwrap_err();
    assert_eq!(low.errors()[0].code, "min");
    assert_eq!(low.errors()[0].message, "must be >= 18");

    let high = integer.validate(&json!({"age": 121})).unwrap_err();
    assert_eq!(high.errors()[0].code, "max");
    assert_eq!(high.errors()[0].message, "must be <= 120");

    let number = Schema::object().field("ratio", Field::number().required().min(1.5).max(2.5));
    assert!(number.validate(&json!({"ratio": 1.5})).is_ok());
    assert!(number.validate(&json!({"ratio": 2.5})).is_ok());

    let low = number.validate(&json!({"ratio": 1.4})).unwrap_err();
    assert_eq!(low.errors()[0].message, "must be >= 1.5");

    let high = number.validate(&json!({"ratio": 2.6})).unwrap_err();
    assert_eq!(high.errors()[0].message, "must be <= 2.5");

    let both = Schema::object().field("x", Field::integer().min(5.0).max(1.0));
    let errors = both.validate(&json!({"x": 3})).unwrap_err();
    assert_eq!(codes(&errors), vec![("x", "min"), ("x", "max")]);
}

#[test]
fn boolean_type() {
    let schema = Schema::object().field("active", Field::boolean().required());
    assert!(schema.validate(&json!({"active": true})).is_ok());
    assert!(schema.validate(&json!({"active": false})).is_ok());

    for value in &[json!("true"), json!(1), json!(null)] {
        let errors = schema.validate(&json!({"active": value})).unwrap_err();
        assert_eq!(errors.errors()[0].code, "type", "value {value}");
        let expected = if value.is_null() {
            "must not be null"
        } else {
            "must be a boolean"
        };
        assert_eq!(errors.errors()[0].message, expected);
    }
}

#[test]
fn one_of_integer_number_string_and_any() {
    let role = Schema::object().field(
        "role",
        Field::string()
            .required()
            .one_of(vec![json!("admin"), json!("user")]),
    );
    assert!(role.validate(&json!({"role": "admin"})).is_ok());
    assert!(role.validate(&json!({"role": "user"})).is_ok());

    let errors = role.validate(&json!({"role": "guest"})).unwrap_err();
    assert_eq!(errors.errors()[0].code, "one_of");
    assert_eq!(
        errors.errors()[0].message,
        "must be one of the allowed values"
    );

    let mixed = Schema::object().field(
        "value",
        Field::any()
            .required()
            .one_of(vec![json!(1), json!("x"), json!(null)]),
    );
    assert!(mixed.validate(&json!({"value": 1})).is_ok());
    assert!(mixed.validate(&json!({"value": "x"})).is_ok());
    assert!(mixed.validate(&json!({"value": 2})).is_err());
}

#[test]
fn nested_objects_and_nested_paths() {
    let user = Schema::object()
        .field("name", Field::string().required())
        .field("age", Field::integer().min(18.0));
    let schema = Schema::object()
        .field("user", Field::object(user).required())
        .field(
            "profile",
            Field::object(Schema::object().field("bio", Field::string().required())),
        );

    assert!(schema
        .validate(&json!({"user": {"name": "Ada", "age": 36}}))
        .is_ok());

    let errors = schema.validate(&json!({"user": {"age": 12}})).unwrap_err();
    assert_eq!(
        codes(&errors),
        vec![("user.name", "required"), ("user.age", "min")]
    );

    let wrong_type = schema.validate(&json!({"user": "Ada"})).unwrap_err();
    assert_eq!(wrong_type.errors()[0].path, "user");
    assert_eq!(wrong_type.errors()[0].code, "type");
    assert_eq!(wrong_type.errors()[0].message, "must be an object");

    // Optional nested object is skipped when missing.
    assert!(schema.validate(&json!({"user": {"name": "Ada"}})).is_ok());

    let missing_nested = schema
        .validate(&json!({"user": {"name": "Ada"}, "profile": {}}))
        .unwrap_err();
    assert_eq!(missing_nested.errors()[0].path, "profile.bio");
    assert_eq!(missing_nested.errors()[0].code, "required");
}

#[test]
fn arrays_lengths_items_and_paths() {
    let schema = Schema::object()
        .field(
            "tags",
            Field::array(Field::string().min_len(2))
                .min_len(1)
                .max_len(2),
        )
        .field("nums", Field::array(Field::integer()))
        .field(
            "items",
            Field::array(Field::object(
                Schema::object().field("name", Field::string().required()),
            )),
        );

    assert!(schema.validate(&json!({"tags": ["ok", "go"]})).is_ok());

    let wrong_type = schema.validate(&json!({"tags": "ok"})).unwrap_err();
    assert_eq!(wrong_type.errors()[0].code, "type");
    assert_eq!(wrong_type.errors()[0].message, "must be an array");

    let empty = schema.validate(&json!({"tags": []})).unwrap_err();
    assert_eq!(empty.errors()[0].code, "min_length");
    assert_eq!(empty.errors()[0].message, "must contain at least 1 items");

    let too_many = schema
        .validate(&json!({"tags": ["a", "b", "c"]}))
        .unwrap_err();
    assert_eq!(too_many.errors()[0].code, "max_length");
    assert_eq!(too_many.errors()[0].message, "must contain at most 2 items");
    assert_eq!(too_many.errors()[1].path, "tags[0]");
    assert_eq!(too_many.errors()[1].code, "min_length");

    let bad_item = schema.validate(&json!({"nums": [1, "x", 3]})).unwrap_err();
    assert_eq!(bad_item.errors()[0].path, "nums[1]");
    assert_eq!(bad_item.errors()[0].code, "type");
    assert_eq!(bad_item.errors()[0].message, "must be an integer");

    let nested = schema
        .validate(&json!({"items": [{"name": 4}, {}]}))
        .unwrap_err();
    assert_eq!(
        codes(&nested),
        vec![("items[0].name", "type"), ("items[1].name", "required")]
    );

    // Optional item? Items exist whenever they are visited; required only
    // matters for object fields missing from an object.
    let item_null = Schema::object().field("values", Field::array(Field::string()));
    let errors = item_null
        .validate(&json!({"values": ["a", null]}))
        .unwrap_err();
    assert_eq!(errors.errors()[0].path, "values[1]");
    assert_eq!(errors.errors()[0].code, "type");
    assert_eq!(errors.errors()[0].message, "must not be null");
}

#[test]
fn arrays_of_arrays_use_combined_paths() {
    let schema = Schema::object().field("matrix", Field::array(Field::array(Field::integer())));
    assert!(schema.validate(&json!({"matrix": [[1, 2], [3]]})).is_ok());
    let errors = schema.validate(&json!({"matrix": [[1, "x"]]})).unwrap_err();
    assert_eq!(errors.errors()[0].path, "matrix[0][1]");
    assert_eq!(errors.errors()[0].code, "type");
}

#[test]
fn unknown_fields_allowed_by_default_and_denied_when_requested() {
    let open = Schema::object().field("a", Field::integer());
    assert!(open.validate(&json!({"a": 1, "extra": true})).is_ok());

    let closed = Schema::object()
        .field("a", Field::integer().required())
        .field("b", Field::string())
        .deny_unknown_fields();
    assert!(closed.validate(&json!({"a": 1, "b": "x"})).is_ok());

    let errors = closed
        .validate(&json!({"a": "bad", "b": "x", "extra": 1, "zzz": 2}))
        .unwrap_err();
    assert_eq!(
        codes(&errors),
        vec![
            ("a", "type"),
            ("extra", "unknown_field"),
            ("zzz", "unknown_field")
        ]
    );
    assert_eq!(errors.errors()[1].message, "is not allowed");

    let nested = Schema::object().field(
        "user",
        Field::object(
            Schema::object()
                .field("name", Field::string())
                .deny_unknown_fields(),
        ),
    );
    let errors = nested
        .validate(&json!({"user": {"name": "Ada", "extra": 1}}))
        .unwrap_err();
    assert_eq!(errors.errors()[0].path, "user.extra");
    assert_eq!(errors.errors()[0].code, "unknown_field");
}

#[test]
fn root_must_be_an_object() {
    let schema = Schema::object().field("name", Field::string());

    for value in &[json!(null), json!([]), json!("x"), json!(1), json!(true)] {
        let errors = schema.validate(value).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors.errors()[0].path, "");
        assert_eq!(errors.errors()[0].code, "type");
        assert_eq!(errors.errors()[0].message, "must be an object");
        assert_eq!(errors.messages(), vec!["must be an object".to_owned()]);
        assert_eq!(errors.to_string(), "must be an object");
    }

    assert!(Schema::object().validate(&json!({})).is_ok());
    assert!(Schema::object().is_valid(&json!({"anything": 1})));
    assert!(!Schema::object().is_valid(&json!([])));
}

#[test]
fn field_order_and_multiple_errors() {
    let schema = Schema::object()
        .field("first", Field::string().required())
        .field("second", Field::integer().required());

    let errors = schema.validate(&json!({})).unwrap_err();
    assert_eq!(
        codes(&errors),
        vec![("first", "required"), ("second", "required")]
    );

    let errors = schema
        .validate(&json!({"first": 1, "second": "x"}))
        .unwrap_err();
    assert_eq!(codes(&errors), vec![("first", "type"), ("second", "type")]);
}

#[test]
fn messages_for_path_display_and_default_errors() {
    let schema = Schema::object()
        .field("name", Field::string().required().min_len(3))
        .field("tags", Field::array(Field::string().min_len(2)));

    let errors = schema
        .validate(&json!({"name": "Al", "tags": ["a"]}))
        .unwrap_err();
    assert_eq!(
        errors.messages(),
        vec![
            "name: must be at least 3 characters".to_owned(),
            "tags[0]: must be at least 2 characters".to_owned(),
        ]
    );
    assert_eq!(
        errors.to_string(),
        "name: must be at least 3 characters; tags[0]: must be at least 2 characters"
    );

    let name_errors = errors.for_path("name");
    assert_eq!(name_errors.len(), 1);
    assert_eq!(name_errors[0].code, "min_length");
    assert!(errors.for_path("missing").is_empty());
    assert_eq!(errors.len(), 2);
    assert!(!errors.is_empty());

    let empty = ValidationErrors::default();
    assert_eq!(empty.len(), 0);
    assert!(empty.is_empty());
    assert!(empty.errors().is_empty());
    assert!(empty.messages().is_empty());
    assert_eq!(empty.to_string(), "");

    // Error trait object is usable.
    let boxed: Box<dyn std::error::Error> = Box::new(errors);
    assert!(boxed.to_string().contains("name:"));
}

#[test]
fn any_field_accepts_every_non_null_type() {
    let schema = Schema::object().field("data", Field::any().required());
    for value in &[
        json!("text"),
        json!(1),
        json!(1.5),
        json!(true),
        json!([1, 2]),
        json!({"a": 1}),
    ] {
        assert!(
            schema.validate(&json!({"data": value})).is_ok(),
            "value {value}"
        );
    }
    let errors = schema.validate(&json!({})).unwrap_err();
    assert_eq!(errors.errors()[0].code, "required");
}

#[test]
fn type_failure_skips_later_constraints_and_one_of() {
    let schema = Schema::object().field(
        "name",
        Field::string()
            .required()
            .min_len(5)
            .one_of(vec![json!("admin")]),
    );
    let errors = schema.validate(&json!({"name": 42})).unwrap_err();
    assert_eq!(codes(&errors), vec![("name", "type")]);

    let integer = Schema::object().field(
        "age",
        Field::integer().min(18.0).max(20.0).one_of(vec![json!(30)]),
    );
    let errors = integer.validate(&json!({"age": "36"})).unwrap_err();
    assert_eq!(codes(&errors), vec![("age", "type")]);
}

#[test]
fn null_is_decided_before_one_of() {
    let non_nullable =
        Schema::object().field("value", Field::any().required().one_of(vec![json!(null)]));
    let errors = non_nullable.validate(&json!({"value": null})).unwrap_err();
    assert_eq!(errors.errors()[0].code, "type");
    assert_eq!(errors.errors()[0].message, "must not be null");

    let nullable = Schema::object().field("value", Field::any().nullable().one_of(vec![json!(1)]));
    assert!(nullable.validate(&json!({"value": null})).is_ok());
    assert!(nullable.validate(&json!({"value": 1})).is_ok());
    assert_eq!(
        nullable
            .validate(&json!({"value": 2}))
            .unwrap_err()
            .errors()[0]
            .code,
        "one_of"
    );
}

#[test]
fn field_names_with_dots_are_used_literally_in_paths() {
    let schema = Schema::object().field("a.b", Field::string().required());
    let errors = schema.validate(&json!({})).unwrap_err();
    assert_eq!(errors.errors()[0].path, "a.b");
    assert_eq!(errors.for_path("a.b").len(), 1);
}

#[test]
fn optional_method_resets_required_and_constraints_still_apply_when_present() {
    let schema = Schema::object().field("name", Field::string().required().optional().max_len(3));
    assert!(schema.validate(&json!({})).is_ok());
    let errors = schema.validate(&json!({"name": "long"})).unwrap_err();
    assert_eq!(errors.errors()[0].code, "max_length");

    // Empty schema still requires the root to be an object.
    let empty = Schema::object();
    assert!(empty.validate(&json!({})).is_ok());
    assert!(empty.validate(&json!(1)).is_err());
}
