use std::io::Cursor;

#[test]
#[cfg(not(any(feature = "chrono", feature = "jiff")))]
/// Test parsing the `timestamp` attribute of the `testsuites`, `testsuite`
/// and `testcase` elements
fn test_timestamps_as_string() {
    let xml = r#"
<testsuites timestamp="2025-09-28T11:11:11+00:00">
 <testsuite name="suite1" timestamp="2025-09-28T12:34:56+00:00">
   <testcase classname="foo1" name="test1" timestamp="2025-09-28T22:33:44+00:00"/>
   <testcase classname="foo2" name="test2"/>
 </testsuite>
</testsuites>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_ok());
    let tss = r.unwrap();
    assert_eq!(tss.timestamp, Some("2025-09-28T11:11:11+00:00".to_string()));
    assert_eq!(tss.suites.len(), 1);
    let ts = &tss.suites[0];
    assert_eq!(ts.name, "suite1");
    assert_eq!(ts.timestamp, Some("2025-09-28T12:34:56+00:00".to_string()));
    assert_eq!(ts.cases.len(), 2);
    let tc = &ts.cases[0];
    assert_eq!(tc.name, "foo1::test1");
    assert_eq!(tc.timestamp, Some("2025-09-28T22:33:44+00:00".to_string()));
    let tc = &ts.cases[1];
    assert_eq!(tc.name, "foo2::test2");
    assert_eq!(tc.timestamp, None);
}

#[test]
#[cfg(all(feature = "chrono", not(feature = "jiff")))]
/// Test parsing the `timestamp` attribute of the `testsuites`, `testsuite`
/// and `testcase` elements
fn test_timestamps_as_datetime() {
    use chrono::{TimeZone, Utc};
    let xml = r#"
<testsuites timestamp="2025-09-28T11:11:11+00:00">
 <testsuite name="suite1" timestamp="2025-09-28T12:34:56+00:00">
   <testcase classname="foo1" name="test1" timestamp="2025-09-28T22:33:44+00:00"/>
   <testcase classname="foo2" name="test2">
    <flakyFailure type="SomeFlakyType" message="Flaky message" timestamp="2025-09-28T10:20:30+00:00">
      Failure details
    </flakyFailure>
   </testcase>
 </testsuite>
</testsuites>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_ok());
    let tss = r.unwrap();
    let dt = Utc.with_ymd_and_hms(2025, 9, 28, 11, 11, 11).unwrap();
    assert_eq!(tss.timestamp, Some(dt));
    assert_eq!(tss.suites.len(), 1);
    let ts = &tss.suites[0];
    assert_eq!(ts.name, "suite1");
    let dt = Utc.with_ymd_and_hms(2025, 9, 28, 12, 34, 56).unwrap();
    assert_eq!(ts.timestamp, Some(dt));
    assert_eq!(ts.cases.len(), 2);
    let tc = &ts.cases[0];
    assert_eq!(tc.name, "foo1::test1");
    let dt = Utc.with_ymd_and_hms(2025, 9, 28, 22, 33, 44).unwrap();
    assert_eq!(tc.timestamp, Some(dt));
    let tc = &ts.cases[1];
    assert_eq!(tc.name, "foo2::test2");
    assert_eq!(tc.timestamp, None);
    let ff = &tc.reruns[0];
    let dt = Utc.with_ymd_and_hms(2025, 9, 28, 10, 20, 30).unwrap();
    assert_eq!(ff.timestamp, Some(dt));
}

#[test]
#[cfg(feature = "jiff")]
/// Test parsing the `timestamp` attribute of the `testsuites`, `testsuite`
/// and `testcase` elements
fn test_timestamps_as_jiff_timestamp() {
    use jiff::{Timestamp, civil::date, tz::TimeZone};

    /// Build the [`Timestamp`] for the given UTC date and time
    fn utc(y: i16, m: i8, d: i8, h: i8, mi: i8, s: i8) -> Timestamp {
        TimeZone::UTC
            .to_timestamp(date(y, m, d).at(h, mi, s, 0))
            .unwrap()
    }

    let xml = r#"
<testsuites timestamp="2025-09-28T11:11:11+00:00">
 <testsuite name="suite1" timestamp="2025-09-28T12:34:56+00:00">
   <testcase classname="foo1" name="test1" timestamp="2025-09-28T22:33:44+00:00"/>
   <testcase classname="foo2" name="test2">
    <flakyFailure type="SomeFlakyType" message="Flaky message" timestamp="2025-09-28T10:20:30+00:00">
      Failure details
    </flakyFailure>
   </testcase>
 </testsuite>
</testsuites>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_ok());
    let tss = r.unwrap();
    assert_eq!(tss.timestamp, Some(utc(2025, 9, 28, 11, 11, 11)));
    assert_eq!(tss.suites.len(), 1);
    let ts = &tss.suites[0];
    assert_eq!(ts.name, "suite1");
    assert_eq!(ts.timestamp, Some(utc(2025, 9, 28, 12, 34, 56)));
    assert_eq!(ts.cases.len(), 2);
    let tc = &ts.cases[0];
    assert_eq!(tc.name, "foo1::test1");
    assert_eq!(tc.timestamp, Some(utc(2025, 9, 28, 22, 33, 44)));
    let tc = &ts.cases[1];
    assert_eq!(tc.name, "foo2::test2");
    assert_eq!(tc.timestamp, None);
    let ff = &tc.reruns[0];
    assert_eq!(ff.timestamp, Some(utc(2025, 9, 28, 10, 20, 30)));
}

#[test]
#[cfg(feature = "jiff")]
/// Test that a `timestamp` attribute with a non-UTC offset is normalized to
/// the right instant
fn test_timestamps_as_jiff_timestamp_with_offset() {
    let xml = r#"
<testsuite name="suite1" timestamp="2025-09-28T14:34:56+02:00"/>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_ok());
    let tss = r.unwrap();
    let ts = &tss.suites[0];
    assert_eq!(
        ts.timestamp,
        Some("2025-09-28T12:34:56Z".parse::<jiff::Timestamp>().unwrap())
    );
}

#[test]
#[cfg(any(feature = "chrono", feature = "jiff"))]
/// Test that an invalid `timestamp` attribute is reported as an error
fn test_invalid_timestamp() {
    let xml = r#"
<testsuite name="suite1" timestamp="not a timestamp"/>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_err());
}

/// Timestamp forms emitted by common reporters that all denote
/// `2025-09-29T07:50:12Z` once parsed.
const UTC_FORMS: &[&str] = &[
    "2025-09-29T07:50:12Z",
    "2025-09-29T07:50:12",
    "2025-09-29t07:50:12",
    // Space or tab instead of the `T` separator
    "2025-09-29 07:50:12",
    "2025-09-29\t07:50:12",
    "2025-09-29 T07:50:12",
    // Surrounding whitespace, trimmed
    " 2025-09-29T07:50:12Z ",
    // Whitespace before the offset, removed
    "2025-09-29T07:50:12 Z",
    "2025-09-29T09:50:12+02:00",
    "2025-09-29T09:50:12 +02:00",
    // Colon-less offset, rewritten as `+02:00`
    "2025-09-29T09:50:12+0200",
    // Hours-only offset, rewritten as `+02:00`
    "2025-09-29T09:50:12+02",
    // Negative colon-less offset
    "2025-09-29T05:50:12-0200",
    // Negative hours-only offset
    "2025-09-29T05:50:12-02",
    // Whitespace and colon-less offset combined
    "2025-09-29T09:50:12 +0200",
];

#[test]
fn test_reporter_timestamps() {
    #[cfg(any(feature = "chrono", feature = "jiff"))]
    let expected = "2025-09-29T07:50:12Z"
        .parse::<junit_parser::TimeStamp>()
        .unwrap();
    for &input in UTC_FORMS {
        let xml = format!(r#"<testsuites timestamp="{input}"></testsuites>"#);
        let actual = junit_parser::from_reader(Cursor::new(xml))
            .unwrap()
            .timestamp
            .unwrap();
        #[cfg(any(feature = "chrono", feature = "jiff"))]
        assert_eq!(actual, expected, "{input}");
        #[cfg(not(any(feature = "chrono", feature = "jiff")))]
        assert_eq!(actual, input);
    }
    for (input, _utc) in [
        ("2025-09-29T07:50:12.444Z", "2025-09-29T07:50:12.444Z"),
        (
            "2025-09-29T07:50:12.344434333Z",
            "2025-09-29T07:50:12.344434333Z",
        ),
        ("2025-09-29T07:50:12.123", "2025-09-29T07:50:12.123Z"),
    ] {
        let xml = format!(r#"<testsuites timestamp="{input}"></testsuites>"#);
        let actual = junit_parser::from_reader(Cursor::new(xml))
            .unwrap()
            .timestamp
            .unwrap();
        #[cfg(any(feature = "chrono", feature = "jiff"))]
        assert_eq!(
            actual,
            _utc.parse::<junit_parser::TimeStamp>().unwrap(),
            "{input}"
        );
        #[cfg(not(any(feature = "chrono", feature = "jiff")))]
        assert_eq!(actual, input);
    }
}

#[test]
#[cfg(feature = "jiff")]
fn test_jiff_offsetless_timestamps() {
    for (input, utc) in [
        ("2025-09-29T07:50", "2025-09-29T07:50Z"),
        ("20250929T075012", "20250929T075012Z"),
    ] {
        let xml = format!(r#"<testsuites timestamp="{input}"></testsuites>"#);
        let actual = junit_parser::from_reader(Cursor::new(xml))
            .unwrap()
            .timestamp
            .unwrap();
        assert_eq!(
            actual,
            utc.parse::<junit_parser::TimeStamp>().unwrap(),
            "{input}"
        );
    }
}

#[test]
#[cfg(any(feature = "chrono", feature = "jiff"))]
fn test_invalid_offsetless_time() {
    let xml = r#"<testsuites timestamp="2025-09-29T99:99:99"></testsuites>"#;
    assert!(junit_parser::from_reader(Cursor::new(xml)).is_err());
}

#[test]
#[cfg(any(feature = "chrono", feature = "jiff"))]
/// Test that an invalid date is still reported as an error after normalization
fn test_invalid_out_of_range_timestamp() {
    let xml = r#"
<testsuite name="suite1" timestamp="2025-09-29T99:99:99"/>
 "#;
    let cursor = Cursor::new(xml);
    let r = junit_parser::from_reader(cursor);
    assert!(r.is_err());
}

#[test]
#[cfg(all(feature = "chrono", not(feature = "jiff")))]
/// Test parsing timestamps emitted by common test reporters
fn test_reporter_timestamps_as_datetime() {
    use chrono::NaiveDate;

    // Playwright, Cypress (no offset, assumed UTC), cucumber-rust
    let cases = [
        ("2025-09-29T07:50:12.444Z", 444_000_000),
        ("2025-09-29T07:50:12", 0),
        ("2025-09-29T07:50:12.344434333Z", 344_434_333),
    ];
    for (input, nanos) in cases {
        let xml = format!(r#"<testsuite name="suite1" timestamp="{input}"/>"#);
        let tss = junit_parser::from_reader(Cursor::new(xml)).unwrap();
        let expected = NaiveDate::from_ymd_opt(2025, 9, 29)
            .unwrap()
            .and_hms_nano_opt(7, 50, 12, nanos)
            .unwrap()
            .and_utc();
        assert_eq!(tss.suites[0].timestamp, Some(expected), "{input}");
    }
}

#[test]
#[cfg(feature = "jiff")]
/// Test parsing timestamps emitted by common test reporters
fn test_reporter_timestamps_as_jiff_timestamp() {
    // Playwright, Cypress (no offset, assumed UTC), cucumber-rust
    let cases = [
        ("2025-09-29T07:50:12.444Z", "2025-09-29T07:50:12.444Z"),
        ("2025-09-29T07:50:12", "2025-09-29T07:50:12Z"),
        (
            "2025-09-29T07:50:12.344434333Z",
            "2025-09-29T07:50:12.344434333Z",
        ),
    ];
    for (input, expected) in cases {
        let xml = format!(r#"<testsuite name="suite1" timestamp="{input}"/>"#);
        let tss = junit_parser::from_reader(Cursor::new(xml)).unwrap();
        let expected = expected.parse::<jiff::Timestamp>().unwrap();
        assert_eq!(tss.suites[0].timestamp, Some(expected), "{input}");
    }
}

#[test]
#[cfg(all(feature = "chrono", not(feature = "jiff")))]
/// Test the exact instants parsed for the normalized timestamp forms, with
/// the expected value constructed independently of the parser under test
fn test_normalized_timestamps_as_datetime() {
    use chrono::NaiveDate;

    let expected = NaiveDate::from_ymd_opt(2025, 9, 29)
        .unwrap()
        .and_hms_opt(7, 50, 12)
        .unwrap()
        .and_utc();
    for &input in UTC_FORMS {
        let xml = format!(r#"<testsuite name="suite1" timestamp="{input}"/>"#);
        let tss = junit_parser::from_reader(Cursor::new(xml)).unwrap();
        assert_eq!(tss.suites[0].timestamp, Some(expected), "{input}");
    }
}

#[test]
#[cfg(feature = "jiff")]
/// Test the exact instants parsed for the normalized timestamp forms, with
/// the expected value constructed independently of the parser under test
fn test_normalized_timestamps_as_jiff_timestamp() {
    use jiff::{civil::date, tz::TimeZone};

    let expected = TimeZone::UTC
        .to_timestamp(date(2025, 9, 29).at(7, 50, 12, 0))
        .unwrap();
    for &input in UTC_FORMS {
        let xml = format!(r#"<testsuite name="suite1" timestamp="{input}"/>"#);
        let tss = junit_parser::from_reader(Cursor::new(xml)).unwrap();
        assert_eq!(tss.suites[0].timestamp, Some(expected), "{input}");
    }
}
