pub fn add(a: u8, b: u8) -> u8 {
    a + b
}

pub fn total(prices: &[u8]) -> u8 {
    prices.iter().fold(0, |sum, price| add(sum, *price))
}
