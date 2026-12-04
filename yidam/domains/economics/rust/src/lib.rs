pub fn gdp_expenditure(c: f64, i: f64, g: f64, nx: f64) -> f64 {
    c + i + g + nx
}

pub fn price_elasticity(pct_qty_change: f64, pct_price_change: f64) -> f64 {
    if pct_price_change == 0.0 {
        0.0
    } else {
        pct_qty_change / pct_price_change
    }
}

pub fn opportunity_cost(foregone: f64, chosen: f64) -> f64 {
    foregone - chosen
}

/// Returns `nominal` expressed in the prices of the base period: `nominal * (base_index /
/// period_index)`, where `period_index` is the price index at the period `nominal` was
/// measured in and `base_index` is the index at the base period.
///
/// The ratio is taken first, and the Python and TypeScript implementations take it first too:
/// the order of operations is part of the parity contract.
///
/// The function holds no index data and does no period alignment. Which index, which month of
/// it, and which base year are the caller's to choose. A price index is positive, so an index
/// at or below zero is not one, and the function returns `0.0`, this domain's value for an
/// undefined result.
pub fn deflate(nominal: f64, period_index: f64, base_index: f64) -> f64 {
    if period_index <= 0.0 || base_index <= 0.0 {
        0.0
    } else {
        nominal * (base_index / period_index)
    }
}
