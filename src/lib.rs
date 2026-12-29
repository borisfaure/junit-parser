//! Library to parse JUnit XML files
//!
//! # Example
//!
//! Parsing a JUnit content
//!
//! ```
//! use std::io::Cursor;
//!     let xml = r#"
//! <testsuite tests="3" failures="1">
//!   <testcase classname="foo1" name="ASuccessfulTest"/>
//!   <testcase classname="foo2" name="AnotherSuccessfulTest"/>
//!   <testcase classname="foo3" name="AFailingTest">
//!     <failure type="NotEnoughFoo"> details about failure </failure>
//!   </testcase>
//! </testsuite>
//! "#;
//!     let cursor = Cursor::new(xml);
//!     let r = junit_parser::from_reader(cursor);
//!     assert!(r.is_ok());
//!     let t = r.unwrap();
//!     assert_eq!(t.suites.len(), 1);
//!     let ts = &t.suites[0];
//!     assert_eq!(ts.tests, 3);
//!     assert_eq!(ts.failures, 1);
//!     assert_eq!(ts.cases.len(), 3);
//!     assert!(ts.cases[0].status.is_success());
//!     assert!(ts.cases[2].status.is_failure());
//! ```
//!
//! # Features
#![cfg_attr(
    feature = "document-features",
    cfg_attr(doc, doc = ::document_features::document_features!())
)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
// Enable feature requirements in the docs from 1.57
// See https://stackoverflow.com/questions/61417452
#![cfg_attr(docsrs, feature(doc_auto_cfg))]

/// Errors
mod errors;

#[cfg(all(feature = "chrono", not(feature = "jiff")))]
use chrono::{DateTime, Utc};
pub use errors::Error;
use quick_xml::Reader as XMLReader;
use quick_xml::escape::unescape;
use quick_xml::events::BytesStart as XMLBytesStart;
use quick_xml::events::Event as XMLEvent;
use quick_xml::name::QName;
use std::borrow::Cow;
#[cfg(feature = "properties_as_hashmap")]
use std::collections::HashMap;
use std::io::prelude::*;
use std::vec::Vec;

/// Type the `timestamp` attributes are parsed into: `jiff::Timestamp` with the
/// `jiff` feature enabled. Timestamps without an offset are treated as UTC.
///
/// When both the `chrono` and the `jiff` features are enabled, `jiff` takes
/// precedence.
#[cfg(feature = "jiff")]
pub type TimeStamp = jiff::Timestamp;

/// Type the `timestamp` attributes are parsed into: `chrono::DateTime<Utc>`
/// with the `chrono` feature enabled. Timestamps without an offset are treated
/// as UTC.
///
/// When both the `chrono` and the `jiff` features are enabled, `jiff` takes
/// precedence.
#[cfg(all(feature = "chrono", not(feature = "jiff")))]
pub type TimeStamp = DateTime<Utc>;

/// Type the `timestamp` attributes are parsed into: the raw [`String`] when
/// neither the `chrono` nor the `jiff` feature is enabled.
#[cfg(not(any(feature = "chrono", feature = "jiff")))]
pub type TimeStamp = String;

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Properties associated to a [`TestSuite`] or a [`TestCase`]
pub struct Properties {
    /// Hashmap of the properties
    #[cfg(feature = "properties_as_hashmap")]
    pub hashmap: HashMap<String, String>,
    /// Vector of the properties
    #[cfg(feature = "properties_as_vector")]
    pub vec: Vec<(String, String)>,
}

/// Parse attributes of a `property` element
fn parse_property<B: BufRead>(
    e: &XMLBytesStart,
    r: Option<&mut XMLReader<B>>,
) -> Result<(String, String), Error> {
    let mut k: Option<String> = None;
    let mut v: Option<String> = None;
    for a in e.attributes() {
        let a = a?;
        match a.key {
            QName("name") => k = Some(try_from_attribute_value_string(a.value)?),
            QName("value") => v = Some(try_from_attribute_value_string(a.value)?),
            _ => {}
        };
    }
    if let Some(r) = r {
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("property") => break,
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("property".to_string()));
                }
                Ok(XMLEvent::Text(e)) => match v {
                    None => v = Some(e.trim().to_string()),
                    Some(ref mut val) => {
                        val.push('\n');
                        val.push_str(e.trim());
                    }
                },
                Ok(XMLEvent::CData(e)) => match v {
                    None => v = Some(e.as_ref().to_string()),
                    Some(ref mut val) => {
                        val.push('\n');
                        val.push_str(e.as_ref());
                    }
                },
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
    }
    match (k, v) {
        (Some(k), Some(v)) => Ok((k, v)),
        (Some(k), None) => Ok((k, "".to_string())),
        _ => Err(Error::MissingPropertyName),
    }
}

impl Properties {
    /// Create a [`Properties`] from a XML `properties` element
    fn from_reader<B: BufRead>(r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut p = Self::default();
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("properties") => break,

                Ok(XMLEvent::Empty(ref e)) if e.name() == QName("property") => {
                    let (k, v) = parse_property::<B>(e, None)?;
                    p.add_property(k, v);
                }
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("property") => {
                    let (k, v) = parse_property(e, Some(r))?;
                    p.add_property(k, v);
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("properties".to_string()));
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(p)
    }

    // `key` and `value` if no feature to store them
    #[cfg_attr(
        all(
            not(feature = "properties_as_hashmap"),
            not(feature = "properties_as_vector")
        ),
        allow(unused_variables)
    )]
    /// Add a property to the set of properties
    fn add_property(&mut self, key: String, value: String) {
        #[cfg(feature = "properties_as_hashmap")]
        self.hashmap.insert(key.clone(), value.clone());
        #[cfg(feature = "properties_as_vector")]
        self.vec.push((key, value));
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, Default)]
/// The kind of rerun or flaky test result
pub enum RerunOrFlakyKind {
    /// Flaky failure
    #[default]
    FlakyFailure,
    /// Flaky error
    FlakyError,
    /// Rerun failure
    RerunFailure,
    /// Rerun error
    RerunError,
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Value from a `<flakyFailure />`, `<rerunFailure />`, `<flakyError />`, `<rerunError />` tag
pub struct RerunOrFlaky {
    /// The `timestamp` attribute
    pub timestamp: Option<TimeStamp>,
    /// The `time` attribute
    pub time: f64,
    /// The `type` attribute
    pub rerun_type: String,
    /// The `message` attribute
    pub message: String,
    /// Body of the tag
    pub text: String,
    /// stdout output from the `system-out` element nested within
    pub system_out: Option<String>,
    /// stderr output from the `system-err` element nested within
    pub system_err: Option<String>,
    /// Stack trace of the flaky failure
    pub stack_trace: Option<String>,
    /// The kind of rerun
    pub kind: RerunOrFlakyKind,
}

impl RerunOrFlaky {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                // The schema specifies 'type' attribute, mapping to rerun_type
                QName("type") => self.rerun_type = try_from_attribute_value_string(a.value)?,
                QName("time") => self.time = try_from_attribute_value_f64(a.value)?,
                QName("timestamp") => {
                    self.timestamp = Some(try_from_attribute_value_timestamp(a.value)?);
                }
                QName("message") => self.message = try_from_attribute_value_string(a.value)?,
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`RerunOrFlaky`] from empty XML tag, requires the kind of rerun/flaky based on the tag name.
    fn new_empty(e: &XMLBytesStart, kind: RerunOrFlakyKind) -> Result<Self, Error> {
        let mut rt = Self {
            kind,
            ..Default::default()
        };
        rt.parse_attributes(e)?;
        Ok(rt)
    }

    /// New [`RerunOrFlaky`] from XML tree, requires the kind of rerun based on the tag name.
    fn from_reader<B: BufRead>(
        e: &XMLBytesStart,
        r: &mut XMLReader<B>,
        kind: RerunOrFlakyKind,
    ) -> Result<Self, Error> {
        let mut rt = Self {
            kind,
            system_out: None,
            system_err: None,
            stack_trace: None,
            ..Default::default()
        };
        rt.parse_attributes(e)?;

        let end_tag_name = e.name();

        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref end_event)) if end_event.name() == end_tag_name => break,
                Ok(XMLEvent::Text(e)) => {
                    if rt.text.is_empty() {
                        rt.text = e.trim().to_string();
                    } else {
                        rt.text.push('\n');
                        rt.text.push_str(e.trim());
                    }
                }
                Ok(XMLEvent::CData(e)) => {
                    if rt.text.is_empty() {
                        rt.text = e.as_ref().to_string();
                    } else {
                        rt.text.push('\n');
                        rt.text.push_str(e.as_ref());
                    }
                }
                Ok(XMLEvent::Start(ref start_event)) => match start_event.name() {
                    QName("system-out") => {
                        if let Some(parsed_content) = parse_system(start_event, r)? {
                            let current_out = rt.system_out.get_or_insert_with(String::new);
                            if !current_out.is_empty() {
                                current_out.push('\n');
                            }
                            current_out.push_str(&parsed_content);
                        }
                    }
                    QName("system-err") => {
                        if let Some(parsed_content) = parse_system(start_event, r)? {
                            let current_err = rt.system_err.get_or_insert_with(String::new);
                            if !current_err.is_empty() {
                                current_err.push('\n');
                            }
                            current_err.push_str(&parsed_content);
                        }
                    }
                    QName("stackTrace") => {
                        // Overwrite stackTrace as multiple instances are unlikely/undefined
                        rt.stack_trace = parse_system(start_event, r)?;
                    }
                    _ => {
                        r.read_to_end_into(start_event.name(), &mut Vec::new())?;
                    }
                },
                Ok(XMLEvent::Empty(ref empty_event)) => match empty_event.name() {
                    QName("system-out") => {}
                    QName("system-err") => {}
                    QName("stackTrace") => {}
                    _ => {}
                },
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile(
                        end_tag_name.into_inner().to_string(),
                    ));
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(rt)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Value from a `<failure />` tag
pub struct TestFailure {
    /// The `message` attribute
    pub message: String,
    /// Body of the `<failure />` tag
    pub text: String,
    /// The `type` attribute
    pub failure_type: String,
}
impl TestFailure {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("type") => self.failure_type = try_from_attribute_value_string(a.value)?,
                QName("message") => self.message = try_from_attribute_value_string(a.value)?,
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`TestFailure`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut tf = Self::default();
        tf.parse_attributes(e)?;
        Ok(tf)
    }

    /// New [`TestFailure`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut tf = Self::default();
        tf.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("failure") => break,
                Ok(XMLEvent::Text(e)) => {
                    if tf.text.is_empty() {
                        tf.text = e.trim().to_string();
                    } else {
                        tf.text.push('\n');
                        tf.text.push_str(e.trim());
                    }
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("failure".to_string()));
                }
                Ok(XMLEvent::CData(e)) => {
                    if tf.text.is_empty() {
                        tf.text = e.as_ref().to_string();
                    } else {
                        tf.text.push('\n');
                        tf.text.push_str(e.as_ref());
                    }
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(tf)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Value from an `<error />` tag
pub struct TestError {
    /// The `message` attribute
    pub message: String,
    /// Body of the `<error />` tag
    pub text: String,
    /// The `type` attribute
    pub error_type: String,
}
impl TestError {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("type") => self.error_type = try_from_attribute_value_string(a.value)?,
                QName("message") => self.message = try_from_attribute_value_string(a.value)?,
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`TestError`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut te = Self::default();
        te.parse_attributes(e)?;
        Ok(te)
    }

    /// New [`TestError`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut te = Self::default();
        te.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("error") => break,
                Ok(XMLEvent::Text(e)) => {
                    if te.text.is_empty() {
                        te.text = e.trim().to_string();
                    } else {
                        te.text.push('\n');
                        te.text.push_str(e.trim());
                    }
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("error".to_string()));
                }
                Ok(XMLEvent::CData(e)) => {
                    if te.text.is_empty() {
                        te.text = e.as_ref().to_string();
                    } else {
                        te.text.push('\n');
                        te.text.push_str(e.as_ref());
                    }
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(te)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Value from a `<skipped />` tag
pub struct TestSkipped {
    /// The `message` attribute
    pub message: String,
    /// Body of the `<skipped />` tag
    pub text: String,
    /// The `type` attribute
    pub skipped_type: String,
}
impl TestSkipped {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("type") => self.skipped_type = try_from_attribute_value_string(a.value)?,
                QName("message") => self.message = try_from_attribute_value_string(a.value)?,
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`TestSkipped`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        Ok(ts)
    }

    /// New [`TestSkipped`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("skipped") => break,
                Ok(XMLEvent::Text(e)) => {
                    if ts.text.is_empty() {
                        ts.text = e.trim().to_string();
                    } else {
                        ts.text.push('\n');
                        ts.text.push_str(e.trim());
                    }
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("skipped".to_string()));
                }
                Ok(XMLEvent::CData(e)) => {
                    if ts.text.is_empty() {
                        ts.text = e.as_ref().to_string();
                    } else {
                        ts.text.push('\n');
                        ts.text.push_str(e.as_ref());
                    }
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(ts)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Status of a test case
pub enum TestStatus {
    /// Success
    #[default]
    Success,
    /// Test case has a `<error />` tag
    Error(TestError),
    /// Test case has a `<failure />` tag
    Failure(TestFailure),
    /// Test case has a `<skipped />` tag
    Skipped(TestSkipped),
}
impl TestStatus {
    /// Returns `true` if the `TestStatus` is [`Success`](#variant.Success).
    pub fn is_success(&self) -> bool {
        matches!(self, TestStatus::Success)
    }
    /// Returns `true` if the `TestStatus` is [`Error(_)`](#variant.Error).
    pub fn is_error(&self) -> bool {
        matches!(self, TestStatus::Error(_))
    }
    /// Returns the contained [`Error(_)`](#variant.Error) value as a reference
    ///
    /// # Panics
    ///
    /// Panics if the value is not an [`Errror(_)`](#variant.Error)
    pub fn error_as_ref(&self) -> &TestError {
        if let TestStatus::Error(e) = self {
            return e;
        }
        panic!("called `TestStatus::error()` on a value that is not TestStatus::Error(_)");
    }

    /// Returns `true` if the `TestStatus` is [`Failure(_)`](#variant.Failure).
    pub fn is_failure(&self) -> bool {
        matches!(self, TestStatus::Failure(_))
    }

    /// Returns the contained [`Failure(_)`](#variant.Failure) value as a reference
    ///
    /// # Panics
    ///
    /// Panics if the value is not a [`Failure(_)`](#variant.Failure)
    pub fn failure_as_ref(&self) -> &TestFailure {
        if let TestStatus::Failure(e) = self {
            return e;
        }
        panic!("called `TestStatus::failure()` on a value that is not TestStatus::Failure(_)");
    }

    /// Returns `true` if the `TestStatus` is [`Skipped(_)`](#variant.Skipped).
    pub fn is_skipped(&self) -> bool {
        matches!(self, TestStatus::Skipped(_))
    }

    /// Returns the contained [`Skipped(_)`](#variant.Skipped) value as a reference
    ///
    /// # Panics
    ///
    /// Panics if the value is not a [`Skipped(_)`](#variant.Skipped)
    pub fn skipped_as_ref(&self) -> &TestSkipped {
        if let TestStatus::Skipped(e) = self {
            return e;
        }
        panic!("called `TestStatus::skipped()` on a value that is not TestStatus::Skipped(_)");
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// A test case
pub struct TestCase {
    /// How long the test case took to run, from the `time` attribute
    pub time: f64,
    /// Name of the test case, from the `name` attribute
    /// If there is a `classname` attribute, store it as `classname::name`
    /// Otherwise if there is a `group` attribute, store it as `group::name`
    /// See [`TestCase::original_name`] for the original name
    pub name: String,
    /// Status of the test case
    pub status: TestStatus,
    /// Original name, from the `name` attribute
    pub original_name: String,
    /// Class name, from the `classname` attribute
    pub classname: Option<String>,
    /// Group name, from the `group` attribute
    pub group: Option<String>,
    /// File source code of the test
    pub file: Option<String>,
    /// Related line in the source code
    pub line: Option<u64>,
    /// stdout output from the `system-out` element
    pub system_out: Option<String>,
    /// stderr output from the `system-err` element
    pub system_err: Option<String>,
    /// Timestamp when the test suite was run, from the `timestamp` attribute
    pub timestamp: Option<TimeStamp>,
    /// Properties of the test case
    pub properties: Properties,
    /// Reruns of the test case
    pub reruns: Vec<RerunOrFlaky>,
}
impl TestCase {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("time") => self.time = try_from_attribute_value_f64(a.value)?,
                QName("name") => self.original_name = try_from_attribute_value_string(a.value)?,
                QName("classname") => {
                    self.classname = Some(try_from_attribute_value_string(a.value)?)
                }
                QName("group") => self.group = Some(try_from_attribute_value_string(a.value)?),
                QName("file") => self.file = Some(try_from_attribute_value_string(a.value)?),
                QName("line") => self.line = Some(try_from_attribute_value_u64(a.value)?),
                QName("timestamp") => {
                    self.timestamp = Some(try_from_attribute_value_timestamp(a.value)?);
                }
                _ => {}
            };
        }
        if let Some(cn) = self.classname.as_ref() {
            self.name = format!("{}::{}", cn, self.original_name);
        } else if let Some(gn) = self.group.as_ref() {
            self.name = format!("{}::{}", gn, self.original_name);
        } else {
            self.name.clone_from(&self.original_name);
        }
        Ok(())
    }

    /// New [`TestCase`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut tc = Self::default();
        tc.parse_attributes(e)?;
        Ok(tc)
    }

    /// New [`TestCase`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut tc = Self {
            system_out: None,
            system_err: None,
            ..Default::default()
        };
        tc.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("testcase") => break,

                Ok(XMLEvent::Empty(ref empty_event)) => match empty_event.name() {
                    QName("system-out") => {
                        if tc.system_out.is_none() {
                            tc.system_out = Some(String::new());
                        }
                    }
                    QName("system-err") => {
                        if tc.system_err.is_none() {
                            tc.system_err = Some(String::new());
                        }
                    }
                    QName("flakyFailure") => {
                        tc.reruns.push(RerunOrFlaky::new_empty(
                            empty_event,
                            RerunOrFlakyKind::FlakyFailure,
                        )?);
                    }
                    QName("flakyError") => {
                        tc.reruns.push(RerunOrFlaky::new_empty(
                            empty_event,
                            RerunOrFlakyKind::FlakyError,
                        )?);
                    }
                    QName("rerunFailure") => {
                        tc.reruns.push(RerunOrFlaky::new_empty(
                            empty_event,
                            RerunOrFlakyKind::RerunFailure,
                        )?);
                    }
                    QName("rerunError") => {
                        tc.reruns.push(RerunOrFlaky::new_empty(
                            empty_event,
                            RerunOrFlakyKind::RerunError,
                        )?);
                    }
                    QName("skipped") => {
                        tc.status = TestStatus::Skipped(TestSkipped::new_empty(empty_event)?);
                    }
                    QName("failure") => {
                        tc.status = TestStatus::Failure(TestFailure::new_empty(empty_event)?);
                    }
                    QName("error") => {
                        tc.status = TestStatus::Error(TestError::new_empty(empty_event)?);
                    }
                    _ => {}
                },

                Ok(XMLEvent::Start(ref start_event)) => match start_event.name() {
                    QName("skipped") => {
                        tc.status = TestStatus::Skipped(TestSkipped::from_reader(start_event, r)?);
                    }
                    QName("failure") => {
                        tc.status = TestStatus::Failure(TestFailure::from_reader(start_event, r)?);
                    }
                    QName("error") => {
                        tc.status = TestStatus::Error(TestError::from_reader(start_event, r)?);
                    }
                    QName("flakyFailure") => {
                        tc.reruns.push(RerunOrFlaky::from_reader(
                            start_event,
                            r,
                            RerunOrFlakyKind::FlakyFailure,
                        )?);
                    }
                    QName("flakyError") => {
                        tc.reruns.push(RerunOrFlaky::from_reader(
                            start_event,
                            r,
                            RerunOrFlakyKind::FlakyError,
                        )?);
                    }
                    QName("rerunFailure") => {
                        tc.reruns.push(RerunOrFlaky::from_reader(
                            start_event,
                            r,
                            RerunOrFlakyKind::RerunFailure,
                        )?);
                    }
                    QName("rerunError") => {
                        tc.reruns.push(RerunOrFlaky::from_reader(
                            start_event,
                            r,
                            RerunOrFlakyKind::RerunError,
                        )?);
                    }
                    QName("system-out") => {
                        if let Some(parsed_content) = parse_system(start_event, r)? {
                            let current_out = tc.system_out.get_or_insert_with(String::new);
                            if !current_out.is_empty() {
                                current_out.push('\n');
                            }
                            current_out.push_str(&parsed_content);
                        }
                    }
                    QName("system-err") => {
                        if let Some(parsed_content) = parse_system(start_event, r)? {
                            let current_err = tc.system_err.get_or_insert_with(String::new);
                            if !current_err.is_empty() {
                                current_err.push('\n');
                            }
                            current_err.push_str(&parsed_content);
                        }
                    }
                    QName("properties") => {
                        tc.properties = Properties::from_reader(r)?;
                    }
                    _ => {
                        r.read_to_end_into(start_event.name(), &mut Vec::new())?;
                    }
                },
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("testcase".to_string()));
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(tc)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// A test suite, containing test cases [`TestCase`](struct.TestCase.html)
pub struct TestSuite {
    /// List of status of tests represented by [`TestCase`]
    pub cases: Vec<TestCase>,
    /// List of tests suites represented by [`TestSuite`]
    pub suites: Vec<TestSuite>,
    /// How long the test suite took to run, from the `time` attribute
    pub time: f64,
    /// Number of tests in the test suite, from the `tests` attribute
    pub tests: u64,
    /// Number of tests in error in the test suite, from the `errors` attribute
    pub errors: u64,
    /// Number of tests in failure in the test suite, from the `failures` attribute
    pub failures: u64,
    /// Number of tests skipped in the test suites, from the `skipped` attribute
    pub skipped: u64,
    /// Number of assertions in the test suites, from the `assertions` attribute
    pub assertions: Option<u64>,
    /// Name of the test suite, from the `name` attribute
    pub name: String,
    /// Timestamp when the test suite was run, from the `timestamp` attribute
    pub timestamp: Option<TimeStamp>,
    /// Hostname where the test suite was run, from the `hostname` attribute
    pub hostname: Option<String>,
    /// Identifier of the test suite, from the `id` attribute
    pub id: Option<String>,
    /// Package of the test suite, from the `package` attribute
    pub package: Option<String>,
    /// Source code file of the test suite, from the `file` attribute
    pub file: Option<String>,
    /// Logger of the test suite, from the `log` attribute
    pub log: Option<String>,
    /// URL of the test suite, from the `uri` attribute
    pub url: Option<String>,
    /// Version of the test suite, from the `version` attribute
    pub version: Option<String>,
    /// stdout output from the `system-out` element
    pub system_out: Option<String>,
    /// stderr output from the `system-err` element
    pub system_err: Option<String>,
    /// Properties of the test suite
    pub properties: Properties,
}
impl TestSuite {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("time") => self.time = try_from_attribute_value_f64(a.value)?,
                QName("tests") => self.tests = try_from_attribute_value_u64(a.value)?,
                QName("errors") => self.errors = try_from_attribute_value_u64(a.value)?,
                QName("failures") => self.failures = try_from_attribute_value_u64(a.value)?,
                QName("skipped") => self.skipped = try_from_attribute_value_u64(a.value)?,
                QName("assertions") => {
                    self.assertions = Some(try_from_attribute_value_u64(a.value)?)
                }
                QName("name") => self.name = try_from_attribute_value_string(a.value)?,
                QName("timestamp") => {
                    self.timestamp = Some(try_from_attribute_value_timestamp(a.value)?);
                }
                QName("hostname") => {
                    self.hostname = Some(try_from_attribute_value_string(a.value)?)
                }
                QName("id") => self.id = Some(try_from_attribute_value_string(a.value)?),
                QName("package") => self.package = Some(try_from_attribute_value_string(a.value)?),
                QName("file") => self.file = Some(try_from_attribute_value_string(a.value)?),
                QName("log") => self.log = Some(try_from_attribute_value_string(a.value)?),
                QName("url") => self.url = Some(try_from_attribute_value_string(a.value)?),
                QName("version") => self.version = Some(try_from_attribute_value_string(a.value)?),
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`TestSuite`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        Ok(ts)
    }

    /// New [`TestSuite`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("testsuite") => break,
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("testsuite") => {
                    ts.suites.push(TestSuite::from_reader(e, r)?);
                }
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("testcase") => {
                    ts.cases.push(TestCase::from_reader(e, r)?);
                }
                Ok(XMLEvent::Empty(ref e)) if e.name() == QName("testcase") => {
                    ts.cases.push(TestCase::new_empty(e)?);
                }
                Ok(XMLEvent::Empty(ref e)) if e.name() == QName("system-out") => {}
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("system-out") => {
                    ts.system_out = parse_system(e, r)?;
                }
                Ok(XMLEvent::Empty(ref e)) if e.name() == QName("system-err") => {}
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("system-err") => {
                    ts.system_err = parse_system(e, r)?;
                }
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("properties") => {
                    ts.properties = Properties::from_reader(r)?;
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("testsuite".to_string()));
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(ts)
    }
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Default)]
/// Struct representing a JUnit report, containing test suites [`TestSuite`](struct.TestSuite.html)
pub struct TestSuites {
    /// List of tests suites represented by [`TestSuite`]
    pub suites: Vec<TestSuite>,
    /// How long the test suites took to run, from the `time` attribute
    pub time: f64,
    /// Number of tests in the test suites, from the `tests` attribute
    pub tests: u64,
    /// Number of tests in error in the test suites, from the `errors` attribute
    pub errors: u64,
    /// Number of tests in failure in the test suites, from the `failures` attribute
    pub failures: u64,
    /// Number of tests skipped in the test suites, from the `skipped` attribute
    pub skipped: u64,
    /// Name of the test suites, from the `name` attribute
    pub name: String,
    /// Timestamp when the test suites were run, from the `timestamp`
    /// attribute
    pub timestamp: Option<TimeStamp>,
}
impl TestSuites {
    /// Fill up `self` with attributes from the XML tag
    fn parse_attributes(&mut self, e: &XMLBytesStart) -> Result<(), Error> {
        for a in e.attributes() {
            let a = a?;
            match a.key {
                QName("time") => self.time = try_from_attribute_value_f64(a.value)?,
                QName("tests") => self.tests = try_from_attribute_value_u64(a.value)?,
                QName("errors") => self.errors = try_from_attribute_value_u64(a.value)?,
                QName("failures") => self.failures = try_from_attribute_value_u64(a.value)?,
                QName("skipped") => self.skipped = try_from_attribute_value_u64(a.value)?,
                QName("name") => self.name = try_from_attribute_value_string(a.value)?,
                QName("timestamp") => {
                    self.timestamp = Some(try_from_attribute_value_timestamp(a.value)?);
                }
                _ => {}
            };
        }
        Ok(())
    }

    /// New [`TestSuites`] from empty XML tag
    fn new_empty(e: &XMLBytesStart) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        Ok(ts)
    }

    /// New [`TestSuites`] from XML tree
    fn from_reader<B: BufRead>(e: &XMLBytesStart, r: &mut XMLReader<B>) -> Result<Self, Error> {
        let mut ts = Self::default();
        ts.parse_attributes(e)?;
        loop {
            let mut buf = Vec::new();
            match r.read_event_into(&mut buf) {
                Ok(XMLEvent::End(ref e)) if e.name() == QName("testsuites") => break,
                Ok(XMLEvent::End(ref e)) if e.name() == QName("testrun") => break,
                Ok(XMLEvent::Start(ref e)) if e.name() == QName("testsuite") => {
                    ts.suites.push(TestSuite::from_reader(e, r)?);
                }
                Ok(XMLEvent::Empty(ref e)) if e.name() == QName("testsuite") => {
                    ts.suites.push(TestSuite::new_empty(e)?);
                }
                Ok(XMLEvent::Eof) => {
                    return Err(Error::UnexpectedEndOfFile("testsuites".to_string()));
                }
                Ok(XMLEvent::Start(ref e)) => {
                    r.read_to_end_into(e.name(), &mut Vec::new())?;
                }
                Err(err) => return Err(err.into()),
                _ => (),
            }
            buf.clear();
        }
        Ok(ts)
    }
}

/// Try to parse attribute value as [`f64`]
fn try_from_attribute_value_f64(value: Cow<str>) -> Result<f64, Error> {
    match value.as_ref() {
        "" => Ok(f64::default()),
        s => Ok(s.parse::<f64>()?),
    }
}

/// Try to parse attribute value as [`u64`]
fn try_from_attribute_value_u64(value: Cow<str>) -> Result<u64, Error> {
    match value.as_ref() {
        "" => Ok(u64::default()),
        s => Ok(s.parse::<u64>()?),
    }
}

/// Try to unescape attribute value as [`String`]
fn try_from_attribute_value_string(value: Cow<str>) -> Result<String, Error> {
    let u = unescape(&value)?;
    Ok(u.to_string())
}

/// Return the byte range of the UTC offset at the end of `value`, if any
#[cfg(any(feature = "chrono", feature = "jiff"))]
fn timestamp_offset_range(value: &str) -> Option<std::ops::Range<usize>> {
    let (date, time) = value.split_once(['T', 't'])?;
    let time_start = date.len() + 1;
    // Ignore a trailing time zone annotation such as `[Europe/Paris]`
    let time = match time.find('[') {
        Some(end) => &time[..end],
        None => time,
    };
    if time.ends_with('Z') || time.ends_with('z') {
        return Some(time_start + time.len() - 1..time_start + time.len());
    }
    let sign = time.rfind(['+', '-'])?;
    let digits = time.as_bytes().get(sign + 1..)?;
    let all_digits = |digits: &[u8]| digits.iter().all(|b| b.is_ascii_digit());
    let valid = match digits.len() {
        2 | 4 => all_digits(digits),
        5 => all_digits(&digits[..2]) && digits[2] == b':' && all_digits(&digits[3..]),
        _ => false,
    };
    valid.then_some(time_start + sign..time_start + time.len())
}

/// Normalize a timestamp value to the RFC 3339 format understood by both
/// `chrono` and `jiff`
///
/// Some test reporters use a space instead of `T` as the date-time separator,
/// omit the colon in the UTC offset, or omit the offset altogether (e.g.
/// Cypress). Timestamps without an offset are assumed to be in UTC.
#[cfg(any(feature = "chrono", feature = "jiff"))]
fn normalize_timestamp(value: &str) -> Cow<'_, str> {
    let value = value.trim();
    let mut normalized = match value.find(|c: char| c.is_whitespace()) {
        Some(index) => {
            let (date, rest) = value.split_at(index);
            let rest: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
            if date.contains(['T', 't']) || rest.starts_with(['T', 't']) {
                Cow::Owned(format!("{date}{rest}"))
            } else {
                Cow::Owned(format!("{date}T{rest}"))
            }
        }
        None => Cow::Borrowed(value),
    };

    if let Some(range) = timestamp_offset_range(&normalized) {
        match range.end - range.start {
            // `+HH` or `-HH`
            3 => normalized.to_mut().insert_str(range.end, ":00"),
            // `+HHMM` or `-HHMM`
            5 => normalized.to_mut().insert(range.end - 2, ':'),
            _ => {}
        }
    } else if !normalized.ends_with(']') {
        normalized.to_mut().push('Z');
    }

    normalized
}

/// Try to parse a timestamp attribute value as a [`TimeStamp`]
fn try_from_attribute_value_timestamp(value: Cow<str>) -> Result<TimeStamp, Error> {
    let u = unescape(&value)?;
    // Values that do not parse as-is are retried in their normalized form
    // (see [`normalize_timestamp`]), which appends `Z` when no offset is
    // present. The original error is retained if the retry also fails.
    #[cfg(any(feature = "chrono", feature = "jiff"))]
    let normalized = normalize_timestamp(&u);
    #[cfg(feature = "jiff")]
    {
        match u.parse::<jiff::Timestamp>() {
            Ok(timestamp) => Ok(timestamp),
            Err(error) => normalized
                .parse::<jiff::Timestamp>()
                .map_err(|_| Error::from(error)),
        }
    }
    #[cfg(all(feature = "chrono", not(feature = "jiff")))]
    {
        match DateTime::parse_from_rfc3339(&u) {
            Ok(timestamp) => Ok(timestamp.with_timezone(&Utc)),
            Err(error) => DateTime::parse_from_rfc3339(&normalized)
                .map(|timestamp| timestamp.with_timezone(&Utc))
                .map_err(|_| Error::from(error)),
        }
    }
    #[cfg(not(any(feature = "chrono", feature = "jiff")))]
    {
        Ok(u.to_string())
    }
}

/// Parse a chunk of xml as system-out or system-err
fn parse_system<B: BufRead>(
    orig: &XMLBytesStart,
    r: &mut XMLReader<B>,
) -> Result<Option<String>, Error> {
    let mut res: Option<String> = Some(String::new());
    loop {
        let mut buf = Vec::new();
        match r.read_event_into(&mut buf) {
            Ok(XMLEvent::End(ref e)) if e.name() == orig.name() => break,
            Ok(XMLEvent::Text(e)) => {
                res.get_or_insert(String::new()).push_str(e.as_ref());
            }
            Ok(XMLEvent::CData(e)) => {
                res.get_or_insert(String::new()).push_str(e.as_ref());
            }
            Ok(XMLEvent::Eof) => {
                return Err(Error::UnexpectedEndOfFile(
                    orig.name().into_inner().to_string(),
                ));
            }
            Ok(XMLEvent::Start(ref e)) => {
                r.read_to_end_into(e.name(), &mut Vec::new())?;
            }
            Err(err) => return Err(err.into()),
            _ => (),
        }
        buf.clear();
    }
    Ok(res)
}

/// Creates a [`TestSuites`](struct.TestSuites.html) structure from a JUnit XML data read from `reader`
///
/// # Example
/// ```
/// use std::io::Cursor;
///     let xml = r#"
/// <testsuite tests="3" failures="1">
///   <testcase classname="foo1" name="ASuccessfulTest"/>
///   <testcase classname="foo2" name="AnotherSuccessfulTest"/>
///   <testcase classname="foo3" name="AFailingTest">
///     <failure type="NotEnoughFoo"> details about failure </failure>
///   </testcase>
/// </testsuite>
/// "#;
///     let cursor = Cursor::new(xml);
///     let r = junit_parser::from_reader(cursor);
///     assert!(r.is_ok());
/// ```
pub fn from_reader<B: BufRead>(reader: B) -> Result<TestSuites, Error> {
    let mut r = XMLReader::from_reader(reader);
    loop {
        let mut buf = Vec::new();
        match r.read_event_into(&mut buf) {
            Ok(XMLEvent::Empty(ref e)) if e.name() == QName("testsuites") => {
                return TestSuites::new_empty(e);
            }
            Ok(XMLEvent::Empty(ref e)) if e.name() == QName("testrun") => {
                return TestSuites::new_empty(e);
            }
            Ok(XMLEvent::Start(ref e)) if e.name() == QName("testsuites") => {
                return TestSuites::from_reader(e, &mut r);
            }
            Ok(XMLEvent::Start(ref e)) if e.name() == QName("testrun") => {
                return TestSuites::from_reader(e, &mut r);
            }
            Ok(XMLEvent::Empty(ref e)) if e.name() == QName("testsuite") => {
                let ts = TestSuite::new_empty(e)?;
                let mut suites = TestSuites::default();
                suites.suites.push(ts);
                return Ok(suites);
            }
            Ok(XMLEvent::Start(ref e)) if e.name() == QName("testsuite") => {
                let ts = TestSuite::from_reader(e, &mut r)?;
                let mut suites = TestSuites::default();
                suites.suites.push(ts);
                return Ok(suites);
            }
            Ok(XMLEvent::Start(ref e)) => {
                r.read_to_end_into(e.name(), &mut Vec::new())?;
            }
            Ok(XMLEvent::Eof) => {
                return Err(Error::UnexpectedEndOfFile("testsuites".to_string()));
            }
            Err(err) => return Err(err.into()),
            _ => (),
        }
        buf.clear();
    }
}
