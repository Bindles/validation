# validation

[![CI](https://github.com/Bindles/validation/actions/workflows/ci.yml/badge.svg)](https://github.com/Bindles/validation/actions/workflows/ci.yml)

Declarative JSON schema validation with messages.

**Ports:** [dry-validation](https://dry-rb.org/gems/dry-validation/) (object
and array schemas, typed fields, constraints, nested paths and error messages).

Part of [#rustports](https://github.com/Bindles/bindles#rust-ports-rustports).

Online: [GitHub][port-repo] · [Docs][port-docs] ·
[How and why][port-blog] · [Map][port-map].

[port-repo]: https://github.com/Bindles/validation
[port-docs]: https://bindles-rust-ports-7k5h3q.freebuff.site/docs/validation
[port-blog]: https://bindles-rust-ports-7k5h3q.freebuff.site/blog/validation-how-and-why
[port-map]: https://github.com/Bindles/bindles#rust-ports-rustports

## Install

Not on crates.io yet. Use a git dependency:

```toml
[dependencies]
validation = { git = "https://github.com/Bindles/validation" }
```

Default dependencies: `serde_json`, `thiserror`.

## Quick start

```rust
use serde_json::json;
use validation::{Field, Schema};

let schema = Schema::object()
    .field("name", Field::string().required().min_len(2))
    .field("age", Field::integer().min(18.0).max(120.0))
    .field(
        "role",
        Field::string().one_of(vec![json!("admin"), json!("user")]),
    )
    .field("tags", Field::array(Field::string().min_len(2)).max_len(3));

let valid = json!({
    "name": "Ada",
    "age": 36,
    "role": "admin",
    "tags": ["rust", "rails"]
});
assert!(schema.validate(&valid).is_ok());

let errors = schema
    .validate(&json!({"name": "A", "age": 12.5, "role": "guest"}))
    .unwrap_err();
assert_eq!(errors.len(), 3);
assert_eq!(errors.errors()[0].path, "name");
assert_eq!(errors.errors()[0].code, "min_length");
assert_eq!(errors.errors()[1].path, "age");
assert_eq!(errors.errors()[1].code, "type");
assert_eq!(errors.errors()[2].path, "role");
assert_eq!(errors.errors()[2].code, "one_of");
assert_eq!(
    errors.messages(),
    vec![
        "name: must be at least 2 characters",
        "age: must be an integer",
        "role: must be one of the allowed values",
    ]
);
```

Nested objects and arrays keep full paths:

```rust
use serde_json::json;
use validation::{Field, Schema};

let schema = Schema::object().field(
    "users",
    Field::array(Field::object(
        Schema::object().field("email", Field::string().required()),
    )),
);

let errors = schema
    .validate(&json!({"users": [{"email": "a@example.com"}, {}]}))
    .unwrap_err();
assert_eq!(errors.errors()[0].path, "users[1].email");
assert_eq!(errors.errors()[0].code, "required");
```

## API

| Item | Purpose |
|---|---|
| `Schema::object()` | Start an object schema; unknown fields are allowed |
| `.field(name, Field)` | Add a field rule; fields validate in insertion order |
| `.deny_unknown_fields()` | Reject keys that are not declared |
| `.validate(&Value)` | Return `Ok(())` or `Err(ValidationErrors)` |
| `.is_valid(&Value)` | Boolean convenience wrapper |
| `Field::string()` | String field; supports `min_len`, `max_len`, `non_blank` |
| `Field::integer()` | JSON integer field; floats are rejected; supports `min`, `max` |
| `Field::number()` | JSON integer or float field; supports `min`, `max` |
| `Field::boolean()` | Boolean field |
| `Field::array(item)` | Array field with per-item rules; supports `min_len`, `max_len` |
| `Field::object(schema)` | Nested object field |
| `Field::any()` | No type check; `null` still requires `.nullable()` |
| `.required()` / `.optional()` | Required (default is optional) |
| `.nullable()` | Allow `null` and skip all other checks for it |
| `.one_of(values)` | Value must equal one of the JSON values |
| `FieldError` | `path`, `code`, `message` |
| `ValidationErrors` | `errors()`, `len()`, `is_empty()`, `for_path()`, `messages()` |

## Behaviour notes and divergences

- Validation order for a field: missing required check, null check, type check,
  then type-specific checks (string `min_len`, `max_len`, `non_blank`; array
  `min_len`, `max_len` then each item; integer/number `min`, `max`; object nested
  fields), then `one_of`. A wrong type returns that one `type` error and skips
  later constraints and `one_of` for that field. For a correct type, string and
  integer/number constraints all run before `one_of`. Array item errors come
  after array length errors. All fields are checked; validation does not stop at
  the first error.
- A present `null` is a `type` error with message `"must not be null"` unless
  the field is `.nullable()`. Nullable fields skip all other checks, including
  `one_of`, when the value is `null`. As a result `one_of` never rejects or
  accepts `null`: make the field nullable to allow it, or leave it non-nullable
  to reject it with the `type` error. Missing optional fields are skipped.
- Field names are joined into paths literally. A field name that contains `.`
  or `[]` still works, but its path can look like a nested path, so prefer plain
  identifier names when paths are parsed by clients.
- Error codes are stable strings: `required`, `type`, `min_length`, `max_length`,
  `blank`, `min`, `max`, `one_of` and `unknown_field`.
- Paths are dot/bracket paths: `user.name`, `tags[0]`,
  `items[0].name`, `matrix[0][1]`. Root type errors use an empty path and
  `messages()` returns the message without a prefix. `Display` joins messages
  with `"; "`.
- String length counts Unicode scalar values (`chars().count()`), not bytes.
  `integer` accepts JSON integers representable as `i64`; floats and very large
  `u64` values are rejected. `number` accepts integers and floats. `min`/`max`
  compare as `f64`; integer message numbers render without `.0` (`18`, `120`).
- Unknown-field errors are added after known field errors, in the key order of
  the `serde_json` map (sorted for the default map).
- Unlike Ruby dry-validation, there are no custom block rules, unions, regex
  patterns, coercion or message localization; error messages are fixed English
  strings. There is no schema inference from structs.

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

The suite covers required/null handling, every field type, string/integer/number
bounds, `non_blank`, `one_of`, nested objects and arrays, combined paths,
unknown fields, root errors, error ordering and messages, and the early return
on type failures.

## License

MIT. See [LICENSE](LICENSE).
