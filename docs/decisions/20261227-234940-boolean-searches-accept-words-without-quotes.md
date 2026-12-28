# Boolean searches accept words without quotes

**klogg:** with the boolean option on, every sub-pattern must be in quotes (`"error" and not("timeout")`); anything else is an error, because klogg hands the expression to exprtk with each quoted piece as a variable (variar/klogg#397).

**kloggr:** a sub-pattern that is one *bare word* needs no quotes: `error and not timeout` is `"error" and not "timeout"`. A bare word is a run of characters other than whitespace and `" ( ) & | !` that is not one of the keywords `and`, `nand`, `or`, `nor`, `xor`, `xnor`, `not` (any case). Phrases with spaces, pieces with those characters and the keywords themselves still need quotes. Quoted expressions parse as before. A predefined filter still counts as a boolean expression (kept as it is when combined) only when its pieces are quoted, so a regex filter such as `a|b` is not reinterpreted.

**Why:** the quotes were the most common boolean-mode error; the excluded characters are exactly the syntax's own, so a bare word can't be mistaken for an operator.

**Code:** `kloggr_core::search::boolean::{parse, parse_quoted, tokenize}`, `search::is_boolean_expression`.
