//! The price verdict for a gear check (plan 0004 T1): one range to read in place of
//! ten listing rows. Listings priced under 60% of the median are left out as stale or
//! bait, then the range of the cheaper half of the rest is the verdict. What was left
//! out is always reported, so the overlay can name it.

use serde::Serialize;

use super::ninja::display_value;
use super::Listing;

/// A listing under this share of the median is left out of the verdict.
const STALE_SHARE: f64 = 0.6;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    /// Range ends in exalt-equivalents.
    pub low: f64,
    pub high: f64,
    /// Range ends as display text, e.g. `"40 E"` or `"1.2 D"`.
    pub low_display: String,
    pub high_display: String,
    /// How many priced listings were left out as under 60% of the median.
    pub left_out: usize,
    /// Display text of the cheapest listing left out, if any.
    pub left_out_from: Option<String>,
}

/// The verdict over `listings`, or `None` when no listing has a known price.
/// Listings whose currency had no rate (`exalt_val` 0) are ignored, not left out.
pub fn verdict(listings: &[Listing], divine: f64) -> Option<Verdict> {
    let mut priced: Vec<&Listing> = listings.iter().filter(|l| l.exalt_val > 0.0).collect();
    if priced.is_empty() {
        return None;
    }
    priced.sort_by(|a, b| a.exalt_val.total_cmp(&b.exalt_val));
    let n = priced.len();
    let median = (priced[(n - 1) / 2].exalt_val + priced[n / 2].exalt_val) / 2.0;
    let left_out = priced
        .iter()
        .take_while(|l| l.exalt_val < median * STALE_SHARE)
        .count();
    let kept = &priced[left_out..];
    let low = kept[0].exalt_val;
    let high = kept[kept.len().div_ceil(2) - 1].exalt_val;
    Some(Verdict {
        low,
        high,
        low_display: display_value(low, divine),
        high_display: display_value(high, divine),
        left_out,
        left_out_from: (left_out > 0).then(|| priced[0].display.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIV: f64 = 945.7;

    fn ls(prices: &[f64]) -> Vec<Listing> {
        prices
            .iter()
            .map(|&p| Listing {
                display: format!("{p} E"),
                exalt_val: p,
                age: String::new(),
                age_hours: None,
            })
            .collect()
    }

    #[test]
    fn stale_outlier_is_left_out_and_the_cheaper_half_is_the_range() {
        // The deck's sample: median 45, so 18 is under 27 and left out; the cheaper
        // half of the other nine is 40, 40, 42, 45, 45.
        let v = verdict(
            &ls(&[18., 40., 40., 42., 45., 45., 48., 50., 50., 55.]),
            DIV,
        )
        .unwrap();
        assert_eq!((v.low, v.high), (40., 45.));
        assert_eq!(
            (v.low_display.as_str(), v.high_display.as_str()),
            ("40 E", "45 E")
        );
        assert_eq!(v.left_out, 1);
        assert_eq!(v.left_out_from.as_deref(), Some("18 E"));
    }

    #[test]
    fn equal_listings_give_a_point_range_and_leave_nothing_out() {
        let v = verdict(&ls(&[30.; 10]), DIV).unwrap();
        assert_eq!((v.low, v.high), (30., 30.));
        assert_eq!(v.left_out, 0);
        assert_eq!(v.left_out_from, None);
    }

    #[test]
    fn one_listing_is_its_own_range() {
        let v = verdict(&ls(&[12.]), DIV).unwrap();
        assert_eq!((v.low, v.high, v.left_out), (12., 12., 0));
    }

    #[test]
    fn two_listings_far_apart_leave_the_cheap_one_out() {
        // Median 55; 10 is under 33.
        let v = verdict(&ls(&[10., 100.]), DIV).unwrap();
        assert_eq!((v.low, v.high, v.left_out), (100., 100., 1));
    }

    #[test]
    fn no_listings_and_unpriced_listings_give_no_verdict() {
        assert_eq!(verdict(&[], DIV), None);
        assert_eq!(verdict(&ls(&[0., 0.]), DIV), None);
    }

    #[test]
    fn unpriced_listings_are_ignored_not_left_out() {
        let v = verdict(&ls(&[0., 40., 42.]), DIV).unwrap();
        assert_eq!((v.low, v.high, v.left_out), (40., 40., 0));
    }

    #[test]
    fn range_ends_at_or_over_a_divine_display_in_divines() {
        let v = verdict(&ls(&[900., 1000., 1100.]), DIV).unwrap();
        assert_eq!(v.low_display, "900 E");
        assert_eq!(v.high_display, "1.06 D");
    }
}
