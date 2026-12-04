def gdp_expenditure(c: float, i: float, g: float, nx: float) -> float:
    return c + i + g + nx

def price_elasticity(pct_qty_change: float, pct_price_change: float) -> float:
    return 0.0 if pct_price_change == 0.0 else pct_qty_change / pct_price_change

def opportunity_cost(foregone: float, chosen: float) -> float:
    return foregone - chosen

def deflate(nominal: float, period_index: float, base_index: float) -> float:
    # The ratio first, as the Rust reference takes it: the order is part of the parity contract.
    if period_index <= 0.0 or base_index <= 0.0:
        return 0.0
    return nominal * (base_index / period_index)
