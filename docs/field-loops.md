# Field loops: write a trait once for all structs and enums
(authored by agents unless marked 🧑) Part of [`cargo macro2code`](../macro2code/README.md); `cargo macro2code loops` prints this page up to the reasons.

Rust cannot loop over the fields of a type. Here you can, in a trait implementation. `cargo macro2code`
copies the loop body once per field into plain Rust before you build, so nothing is looked up while the program runs.

```rust
pub trait Show {
    fn show(&self, out: &mut String);
}
// Simple types: ordinary Rust, yours to write.
impl Show for u64 {
    fn show(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
}
// All structs: `#[cfg(macro2code)]` hides this from the build; only its copies are compiled.
#[cfg(macro2code)]
impl<S: Struct> Show for S {
    fn show(&self, out: &mut String) {
        for field in fields::<S>() {
            out.push_str(field.name);
            out.push('=');
            field.of(self).show(out);
            out.push(' ');
        }
    }
}
// Ask for a copy for this type. Every field's type needs `Show` too, by hand or by this mark.
#[cfg_attr(macro2code, derive(Show))]
struct Size { width: u64, height: u64 }
```
Run `cargo macro2code`, then use it as any trait: `size.show(&mut out)`. For `Size`, the loop became:
```rust
out.push_str("width"); out.push('='); (&self.width).show(out); out.push(' ');
out.push_str("height"); out.push('='); (&self.height).show(out); out.push(' ');
```
`Struct`, `Enum`, `fields`, `slots`, `variants` and `variant!` need no import or dependency: they are gone after copying.
Nor does the trait's name in `derive`: it is looked up in the whole crate.
Trait functions without `self`, such as `fn read(input: &mut Input) -> Result<Self, Error>`, work too, and so does `derive(Read, Show)`.
Run it again after changing the implementation or a marked type; the build fails if you forget.

## In a loop over fields
| write | get |
|---|---|
| `for field in fields::<S>()` | the body, once per field, in order, each copy in its own block. `break`, `continue`, labels, `?` and `return` act as in any loop |
| `field.name` | `"width"`; `"0"` in a tuple struct |
| `field.camel`, `field.lower` | the name in another spelling: `threadId` for `thread_id`, `notfound` for `NotFound` |
| `field.index` | `0`, `1`, ... |
| `field.of(x)`, `field.of_mut(x)` | `&x.width`, `&mut x.width`, for any `x` of type `S` |
| `field::Type` | the field's type, as in `<field::Type as Show>::LIMIT` |
| `field.doc` | its `///` text, `""` if none |
| `field.option("show", "name")` | `Some("w")` if the field has `#[cfg_attr(macro2code, show(name = "w"))]`, `Some("")` for `show(name)`, else `None`. Any names and texts are allowed; use the trait's name in lowercase first |
| `if field.has("show", "skip") { .. } else { .. }` | only the branch that applies: the other is not copied, so it need not compile for this field. Likewise the rest of the body after `if field.has("show", "skip") { continue; }` |

`S::NAME`, `S::DOC` and `S::option(..)`, `S::has(..)` are the same for the type itself.

## Build a value
```rust
let mut found = slots::<S>();              // 1 `Option<field::Type>` per field, all `None`
for field in fields::<S>() {
    found[field] = Some(Read::read(input)?);
}
Ok(found.build())                          // the struct, or the variant for `slots(v)`; panics if a slot is still `None`
```
So fill or refuse empty slots in a loop first.

## Enums
Mark them with the same `derive`. Without an implementation for `E: Enum`, marking an enum is an error; likewise for structs.
```rust
#[cfg(macro2code)]
impl<E: Enum> Show for E {
    fn show(&self, out: &mut String) {
        match self {
            variant!(v) => {               // this arm, once per variant
                out.push_str(v.name);
                for field in fields(v) {   // the fields of this variant
                    field.of(v).show(out);
                }
            }
        }
    }
}
```
`for v in variants::<E>()` visits all variants without a value, e.g. to read one:
`if text == v.name { let mut found = slots(v); ...; return Ok(found.build()); }`.
`v.camel`, `v.lower`, `v.index`, `v.doc`, `v.option(..)` and `v.has(..)` work as for fields.

## Limits
- names, `doc` and `option` are fixed text, so an `if` on them costs nothing while running. Only an `if` on `has` alone leaves a branch out
- types with their own generics and lifetimes work; each type parameter must have the trait too. In a trait that borrows from its input, write
  `impl<'de: 'a, 'a> Read<'de> for &'a str` for the simple types, as serde does
- implementation and types can be in different files of 1 crate, not in different crates. What the implementation uses must then be visible to the types' file, e.g. `pub(crate)`
- types inside a function do not work
- an option that no implementation asks for, such as a misspelled one, is an error
- a loop over fields must be written as `for field in fields::<S>()`, without `.rev()`, `.enumerate()` and so on; use `field.index`
- in format texts, write `{}` with `self` or `field.name` after it, not `{self}`
- keep long code that is equal for all types in ordinary functions and call them: it is then compiled once

## Reasons
- goal: reuse code as macros and generics do, at a smaller compile-time cost, with the right choice being the natural one
- ordinary trait and `derive`, because Rust users and agents know them. Only the loop is new
- the compiler finds the implementation for each field's type, so the tool needs neither types nor our own rules for lists and options
- each generated trait method only calls a plain function in a child module. Measured on 160 types: an edit elsewhere takes 0.51 s, against 1.15 s with the code directly in the trait methods and 0.48 s without traits; same running speed ([measurements](plain-generated-code.md))
- tried on 2026-12-28: 2 new agents, given only this page, each wrote a program they had not seen (settings text; bytes with skipped fields and enums with data). Both used the loops, slots and enums as meant, judged by reading, not compiled (`../experiments/field_loops/by_new_agent_*.rs`). Added since, from what they had to guess or could not express: imports, labels, several traits, `index`, `has`
- open: options are texts only, so a wrong default shows up while running

## How it is built (`macro2code/src/loops.rs`)
- it copies tokens, not the syntax tree, so that it also reaches into calls such as `format!("{}", field.name)`
- 1 child module per implementation and scope of types. It imports what the implementation's file sees, so its names win over the types' file; field types are named in a module below, which sees the types' file
- 1 local variable per field for `slots`, e.g. `found_width`; each copy a labeled block, so `continue` leaves the block and `break` the outer one
- a method stays in the trait implementation, without a function of its own, if it or the type has type parameters, or if it returns a reference
- the check in generated files covers the implementation too: after editing it without running the tool, the build fails
- tests: `macro2code/tests/loops.rs`, with the programs in `experiments/field_loops`
- not settled: whether `found.build()` costs running time through its panic

## In a real project
Measured on a real project: every build and edit faster than with serde, no slower while running ([JSON in a real project](real-project-json.md)). What it taught:
- needed 1 fix: a private field type in a public struct did not compile
- the loops do not reach from a package's library into its own program (`src/main.rs`), which is another crate: move such types into the library
- without other spellings of a name, 32 fields and variants each needed their own `json(name = "..")`. Hence `field.camel` and `v.lower`: 1 mark on the type, asked for with `S::has("json", "camel")`. Other spellings, such as `snake_case` for variants, were not needed yet
