//! Open-Meteo: no key, no account. Off until a town is picked in settings.
use crate::net;
use crate::settings::Place;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day { pub name: String, pub icon: &'static str, pub high: i32, pub low: i32, pub rain: Option<i64> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hour { pub hour: i8, pub icon: &'static str, pub temp: i32, pub rain: Option<i64> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weather { pub temp: i32, pub icon: &'static str, pub sky: &'static str, pub feels: i32, pub humidity: i32, pub wind: i32, pub high: i32, pub low: i32, pub hours: Vec<Hour>, pub days: Vec<Day> }

pub fn icon(code: i64, day: bool) -> &'static str {
    match code { 0 | 1 => if day { "sun" } else { "moon" }, 71..=77 | 85 | 86 => "snow", 51..=67 | 80..=82 | 95..=99 => "rain", _ => "cloud" }
}
/// The weather codes of the World Meteorological Organization, in a word or two.
pub fn words(code: i64) -> &'static str {
    match code {
        0 => "Clear", 1 => "Mostly clear", 2 => "Partly cloudy", 3 => "Cloudy", 45 | 48 => "Fog", 51..=55 => "Drizzle", 56 | 57 | 66 | 67 => "Freezing rain",
        61 => "Light rain", 63 => "Rain", 65 => "Heavy rain", 71 => "Light snow", 73 => "Snow", 75 => "Heavy snow", 77 => "Snow grains", 80 | 81 => "Showers", 82 => "Heavy showers",
        85 | 86 => "Snow showers", 95 => "Thunderstorm", 96 | 99 => "Storm with hail", _ => "",
    }
}

pub fn fetch(p: &Place, fahrenheit: bool) -> Result<(Weather, String), String> {
    let base = net::base("THINGREVIVED_METEO", "https://api.open-meteo.com");
    let unit = if fahrenheit { "temperature_unit=fahrenheit&wind_speed_unit=mph" } else { "temperature_unit=celsius&wind_speed_unit=kmh" };
    // two decimals is about a kilometre: enough for weather, not an address
    let url = format!("{base}/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day\
        &hourly=temperature_2m,weather_code,is_day,precipitation_probability&forecast_hours=9&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=6&timezone=auto&{unit}", p.lat, p.lon);
    let with = serde_json::json!({ "lat": format!("{:.2}", p.lat), "lon": format!("{:.2}", p.lon), "fahrenheit": fahrenheit });
    let v = net::Want { name: "weather", with, url, secs: 20 }.json()?;
    Ok((read(&v).ok_or("no temperature")?, v["timezone"].as_str().unwrap_or("").into()))
}
fn read(v: &serde_json::Value) -> Option<Weather> {
    let round = |x: &serde_json::Value| x.as_f64().map(|f| f.round() as i32);
    let (c, d, h) = (&v["current"], &v["daily"], &v["hourly"]);
    let temp = round(&c["temperature_2m"])?;
    let code = c["weather_code"].as_i64().unwrap_or(3);
    let days = (1..6).filter_map(|i| {
        let date: jiff::civil::Date = d["time"][i].as_str()?.parse().ok()?;
        Some(Day { name: date.strftime("%a").to_string(), icon: icon(d["weather_code"][i].as_i64()?, true), high: round(&d["temperature_2m_max"][i])?, low: round(&d["temperature_2m_min"][i])?, rain: d["precipitation_probability_max"][i].as_i64() })
    }).collect();
    // the first is the hour that is running
    let hours = (1..9).filter_map(|i| {
        let t: jiff::civil::DateTime = h["time"][i].as_str()?.parse().ok()?;
        Some(Hour { hour: t.hour(), icon: icon(h["weather_code"][i].as_i64()?, h["is_day"][i].as_i64() != Some(0)), temp: round(&h["temperature_2m"][i])?, rain: h["precipitation_probability"][i].as_i64() })
    }).collect();
    Some(Weather {
        temp, icon: icon(code, c["is_day"].as_i64() != Some(0)), sky: words(code), feels: round(&c["apparent_temperature"]).unwrap_or(temp), humidity: round(&c["relative_humidity_2m"]).unwrap_or(0), wind: round(&c["wind_speed_10m"]).unwrap_or(0),
        high: round(&d["temperature_2m_max"][0]).unwrap_or(temp), low: round(&d["temperature_2m_min"][0]).unwrap_or(temp), hours, days,
    })
}

pub fn find(name: &str) -> Result<Vec<Place>, String> {
    let base = net::base("THINGREVIVED_GEO", "https://geocoding-api.open-meteo.com");
    let v = net::Want { name: "town", with: serde_json::json!({ "name": name }), url: format!("{base}/v1/search?count=8&name={}", net::encode(name)), secs: 12 }.json()?;
    Ok(v["results"].as_array().into_iter().flatten().filter_map(|r| {
        let region = r["admin1"].as_str().or(r["country"].as_str()).unwrap_or("");
        Some(Place { name: format!("{}, {region}", r["name"].as_str()?), lat: r["latitude"].as_f64()?, lon: r["longitude"].as_f64()? })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forecast() {
        let v = serde_json::json!({ "current": { "temperature_2m": 21.6, "weather_code": 73, "is_day": 0, "wind_speed_10m": 11.5 },
            "hourly": { "time": ["2026-12-24T16:00", "2026-12-24T17:00"], "temperature_2m": [21.6, 20.4], "weather_code": [73, 0], "is_day": [1, 0], "precipitation_probability": [40, null] },
            "daily": { "time": ["2026-12-24", "2026-12-25"], "weather_code": [73, 3], "temperature_2m_max": [25, 34.4], "temperature_2m_min": [15, 17], "precipitation_probability_max": [60, 5] } });
        let w = read(&v).unwrap();
        assert_eq!((w.temp, w.icon, w.sky, w.feels, w.wind, w.high, w.low), (22, "snow", "Snow", 22, 12, 25, 15));
        assert_eq!(w.hours, [Hour { hour: 17, icon: "moon", temp: 20, rain: None }]);
        assert_eq!(w.days, [Day { name: "Fri".into(), icon: "cloud", high: 34, low: 17, rain: Some(5) }]);
        assert!(read(&serde_json::json!({})).is_none());
    }
}
