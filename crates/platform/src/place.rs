//! Where this computer is, as far as Windows knows and lets us know.
use windows::core::*;
use windows::Devices::Geolocation::*;
use windows::Foundation::TimeSpan;

/// Latitude and longitude, to about a kilometre: enough for the weather. An error if Windows may not tell or does not know. Takes a while.
pub fn here() -> Result<(f64, f64)> {
    let (lat, lon) = here_exact()?;
    Ok((coarse(lat), coarse(lon)))
}
/// Latitude and longitude at the highest accuracy Windows can offer, for resolving the street and district.
pub fn here_exact() -> Result<(f64, f64)> {
    let secs = |n: i64| TimeSpan { Duration: n * 10_000_000 };
    // Newer versions of Windows ask the user here, the first time.
    let _ = Geolocator::RequestAccessAsync().and_then(|a| a.join());
    let geo = Geolocator::new()?;
    let _ = geo.SetDesiredAccuracy(PositionAccuracy::High);
    let at = geo.GetGeopositionAsyncWithAgeAndTimeout(secs(300), secs(15))?.join()?.Coordinate()?.Point()?.Position()?;
    Ok((at.Latitude, at.Longitude))
}
pub fn coarse(degrees: f64) -> f64 {
    (degrees * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_place_is_only_told_roughly() {
        assert_eq!([52.123456, -0.004, -33.8688].map(super::coarse), [52.12, 0.0, -33.87]);
    }
}
