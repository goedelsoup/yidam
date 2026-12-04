# economics domain

This domain provides pure calculation functions for introductory microeconomics and macroeconomics. It covers the expenditure-side GDP identity, point price elasticity of demand, opportunity cost, and deflating a nominal value to base-period prices.

## Exposed functions

```rust
/// Returns C + I + G + NX — gross domestic product via the expenditure approach.
pub fn gdp_expenditure(c: f64, i: f64, g: f64, nx: f64) -> f64;

/// Returns pct_qty_change / pct_price_change — point price elasticity of demand.
/// Returns 0.0 if pct_price_change is 0.
pub fn price_elasticity(pct_qty_change: f64, pct_price_change: f64) -> f64;

/// Returns foregone - chosen — the net opportunity cost of a choice expressed as
/// the value of the forgone alternative minus the value of the chosen alternative.
pub fn opportunity_cost(foregone: f64, chosen: f64) -> f64;

/// Returns nominal * (base_index / period_index) — `nominal` in the prices of the base period.
/// Returns 0.0 if either index is at or below zero, since a price index is positive.
pub fn deflate(nominal: f64, period_index: f64, base_index: f64) -> f64;
```

## When to use this domain

Use this domain for teaching or cross-language parity tests of introductory economic identities, and for the arithmetic of a cross-period comparison in nominal currency. The functions are dependency-free and make no assumptions about currency or units.

## What `deflate` leaves to the caller

`deflate` is the arithmetic and nothing else. It holds no index series, does not choose an
index, and does not align periods. Those choices are local to a corpus. One repository deflates
by June CPI-U because the fiscal year it reports on ends on 30 June, and refuses to deflate
across a change in the funding formula it is measuring. The repository's own calculator supplies the two
index values and calls this function. See [Repeated procedures](../../prelude/guidelines/repeated-procedures.md)
for why the split falls there.

The ratio is taken before the multiplication, in all three languages. Multiplying first is
algebraically the same and can differ in the last bit, which the `ratio-first` fixture records.
