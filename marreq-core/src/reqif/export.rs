// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Marreq

//! ReqIF 1.2 export: build XML from Marreq requirements.

use crate::models::Requirement;
use chrono::{SecondsFormat, Utc};
use std::collections::{HashMap, HashSet};

const REQIF_NS: &str = "http://www.omg.org/spec/ReqIF/20110401/reqif.xsd";
const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

fn escape_xml(s: &str) -> String {
    // Line breaks and tabs are written as character references: XML normalizes
    // raw whitespace inside attribute values (e.g. `THE-VALUE`) to spaces.
    s.chars()
        .filter(|c| crate::rich_text::is_xml_char(*c))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#9;")
}

/// An attachment of an exported requirement. `path` is set for ReqIFZ
/// exports: the archive entry the statement links to with `<xhtml:object>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportAttachment {
    pub name: String,
    pub content_type: String,
    pub path: Option<String>,
}

/// `files/1/my plot.png` -> `files/1/my%20plot.png` (each segment encoded).
fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|segment| urlencoding::encode(segment).into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The statement XHTML, with one `<xhtml:object>` per archived attachment
/// (images first) appended inside its `<xhtml:div>`.
fn statement_xhtml(description: &str, attachments: &[ExportAttachment]) -> String {
    let mut xhtml = crate::rich_text::to_xhtml(description);
    let mut linked: Vec<&ExportAttachment> =
        attachments.iter().filter(|a| a.path.is_some()).collect();
    if linked.is_empty() {
        return xhtml;
    }
    linked.sort_by_key(|a| !a.content_type.starts_with("image/"));
    let Some(body) = xhtml.strip_suffix("</xhtml:div>") else {
        return xhtml;
    };
    let mut out = body.to_string();
    out.push_str("<xhtml:p>");
    for a in linked {
        let path = a.path.as_deref().unwrap_or_default();
        out.push_str(&format!(
            "<xhtml:object class=\"{}\" data=\"{}\" type=\"{}\">{}</xhtml:object>",
            crate::reqif::import::MARREQ_OBJECT_CLASS,
            escape_xml(&encode_path(path)),
            escape_xml(&a.content_type),
            escape_xml(&a.name)
        ));
    }
    out.push_str("</xhtml:p></xhtml:div>");
    xhtml = out;
    xhtml
}

fn req_timestamp(req: &Requirement) -> String {
    format!("{}Z", req.update_date.format("%Y-%m-%dT%H:%M:%S"))
}

fn write_hierarchy(
    out: &mut String,
    requirement_id: i32,
    by_id: &HashMap<i32, &Requirement>,
    children: &HashMap<i32, Vec<i32>>,
    visited: &mut HashSet<i32>,
    indent: &str,
) {
    if !visited.insert(requirement_id) {
        return;
    }
    let Some(req) = by_id.get(&requirement_id) else {
        return;
    };
    out.push_str(&format!(
        "\n{indent}<SPEC-HIERARCHY IDENTIFIER=\"sh-{requirement_id}\" LAST-CHANGE=\"{}\">",
        req_timestamp(req)
    ));
    out.push_str(&format!(
        "\n{indent}  <OBJECT><SPEC-OBJECT-REF>so-{requirement_id}</SPEC-OBJECT-REF></OBJECT>"
    ));
    if let Some(child_ids) = children.get(&requirement_id) {
        out.push_str(&format!("\n{indent}  <CHILDREN>"));
        for child_id in child_ids {
            write_hierarchy(
                out,
                *child_id,
                by_id,
                children,
                visited,
                &format!("{indent}    "),
            );
        }
        out.push_str(&format!("\n{indent}  </CHILDREN>"));
    }
    out.push_str(&format!("\n{indent}</SPEC-HIERARCHY>"));
}

/// Build ReqIF 1.2 XML from project name, requirements, optional parent map (req_id -> parent_req_id),
/// optional comments per requirement (req_id -> formatted remarks string) and optional
/// attachments per requirement. Attachment names always go into the `Attachments`
/// attribute; those with a `path` (ReqIFZ) are also linked from the statement.
pub fn to_reqif(
    project_name: &str,
    requirements: &[Requirement],
    parent_map: &HashMap<i32, i32>,
    comments_map: Option<&HashMap<i32, String>>,
    attachments_map: Option<&HashMap<i32, Vec<ExportAttachment>>>,
) -> String {
    let generated_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let mut out = String::new();
    out.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    out.push('\n');
    out.push_str(&format!(
        r#"<REQ-IF xmlns="{}" xmlns:xhtml="{}">"#,
        REQIF_NS, XHTML_NS
    ));
    out.push_str("\n  <THE-HEADER>");
    out.push_str("\n    <REQ-IF-HEADER IDENTIFIER=\"header-marreq\">");
    out.push_str("\n      <CREATION-TIME>");
    out.push_str(&generated_at);
    out.push_str("</CREATION-TIME>");
    out.push_str("\n      <REPOSITORY-ID>Marreq-");
    out.push_str(&escape_xml(project_name));
    out.push_str("</REPOSITORY-ID>");
    out.push_str("\n      <REQ-IF-TOOL-ID>Marreq</REQ-IF-TOOL-ID>");
    // ReqIF 1.2 uses the 20110401 schema whose REQ-IF-VERSION fixed value is 1.0.
    out.push_str("\n      <REQ-IF-VERSION>1.0</REQ-IF-VERSION>");
    out.push_str("\n      <SOURCE-TOOL-ID>Marreq</SOURCE-TOOL-ID>");
    out.push_str("\n      <TITLE>");
    out.push_str(&escape_xml(project_name));
    out.push_str("</TITLE>");
    out.push_str("\n    </REQ-IF-HEADER>");
    out.push_str("\n  </THE-HEADER>");
    out.push_str("\n  <CORE-CONTENT>");
    out.push_str("\n    <REQ-IF-CONTENT>");

    // Datatype definitions (STRING; XHTML for the formatted statement)
    out.push_str("\n      <DATATYPES>");
    out.push_str(&format!(
        "\n        <DATATYPE-DEFINITION-STRING IDENTIFIER=\"dt-string\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"String\" MAX-LENGTH=\"2000000\"/>"
    ));
    out.push_str(&format!(
        "\n        <DATATYPE-DEFINITION-XHTML IDENTIFIER=\"dt-xhtml\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"XHTML\"/>"
    ));
    out.push_str("\n      </DATATYPES>");

    // Spec types and their attribute definitions.
    out.push_str("\n      <SPEC-TYPES>");
    out.push_str(&format!(
        "\n        <SPEC-OBJECT-TYPE IDENTIFIER=\"sot-req\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"Requirement\">"
    ));
    out.push_str("\n          <SPEC-ATTRIBUTES>");
    for (id, name) in [("ad-identifier", "Identifier"), ("ad-title", "Title")] {
        out.push_str(&format!(
            "\n            <ATTRIBUTE-DEFINITION-STRING IDENTIFIER=\"{id}\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"{name}\">"
        ));
        out.push_str(
            "\n              <TYPE><DATATYPE-DEFINITION-STRING-REF>dt-string</DATATYPE-DEFINITION-STRING-REF></TYPE>",
        );
        out.push_str("\n            </ATTRIBUTE-DEFINITION-STRING>");
    }
    // Statement: Marreq statement Markdown exported as XHTML (see `rich_text`).
    out.push_str(&format!(
        "\n            <ATTRIBUTE-DEFINITION-XHTML IDENTIFIER=\"ad-statement\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"Statement\">"
    ));
    out.push_str(
        "\n              <TYPE><DATATYPE-DEFINITION-XHTML-REF>dt-xhtml</DATATYPE-DEFINITION-XHTML-REF></TYPE>",
    );
    out.push_str("\n            </ATTRIBUTE-DEFINITION-XHTML>");
    for (id, name) in [
        ("ad-rationale", "Rationale"),
        ("ad-remarks", "Remarks"),
        ("ad-attachments", "Attachments"),
    ] {
        out.push_str(&format!(
            "\n            <ATTRIBUTE-DEFINITION-STRING IDENTIFIER=\"{id}\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"{name}\">"
        ));
        out.push_str(
            "\n              <TYPE><DATATYPE-DEFINITION-STRING-REF>dt-string</DATATYPE-DEFINITION-STRING-REF></TYPE>",
        );
        out.push_str("\n            </ATTRIBUTE-DEFINITION-STRING>");
    }
    out.push_str("\n          </SPEC-ATTRIBUTES>");
    out.push_str("\n        </SPEC-OBJECT-TYPE>");
    out.push_str(&format!(
        "\n        <SPEC-RELATION-TYPE IDENTIFIER=\"srt-parent\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"DERIVES_FROM\"/>"
    ));
    out.push_str(&format!(
        "\n        <SPECIFICATION-TYPE IDENTIFIER=\"st-document\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\"Requirements document\"/>"
    ));
    out.push_str("\n      </SPEC-TYPES>");

    // Spec objects (one per requirement)
    out.push_str("\n      <SPEC-OBJECTS>");
    for req in requirements {
        let so_id = format!("so-{}", req.id);
        out.push_str("\n        <SPEC-OBJECT IDENTIFIER=\"");
        out.push_str(&escape_xml(&so_id));
        out.push_str("\" LAST-CHANGE=\"");
        out.push_str(&req_timestamp(req));
        out.push_str("\" LONG-NAME=\"");
        out.push_str(&escape_xml(&req.reference_code));
        out.push_str("\">");
        out.push_str("\n          <VALUES>");
        for (value, definition) in [
            (&req.reference_code, "ad-identifier"),
            (&req.title, "ad-title"),
        ] {
            out.push_str("\n            <ATTRIBUTE-VALUE-STRING THE-VALUE=\"");
            out.push_str(&escape_xml(value));
            out.push_str("\"><DEFINITION><ATTRIBUTE-DEFINITION-STRING-REF>");
            out.push_str(definition);
            out.push_str(
                "</ATTRIBUTE-DEFINITION-STRING-REF></DEFINITION></ATTRIBUTE-VALUE-STRING>",
            );
        }
        out.push_str("\n            <ATTRIBUTE-VALUE-XHTML><DEFINITION><ATTRIBUTE-DEFINITION-XHTML-REF>ad-statement</ATTRIBUTE-DEFINITION-XHTML-REF></DEFINITION><THE-VALUE>");
        let attachments = attachments_map
            .and_then(|map| map.get(&req.id))
            .map(Vec::as_slice)
            .unwrap_or_default();
        out.push_str(&statement_xhtml(&req.description, attachments));
        out.push_str("</THE-VALUE></ATTRIBUTE-VALUE-XHTML>");
        if let Some(ref j) = req.justification
            && !j.is_empty()
        {
            out.push_str("\n            <ATTRIBUTE-VALUE-STRING THE-VALUE=\"");
            out.push_str(&escape_xml(j));
            out.push_str("\"><DEFINITION><ATTRIBUTE-DEFINITION-STRING-REF>ad-rationale</ATTRIBUTE-DEFINITION-STRING-REF></DEFINITION></ATTRIBUTE-VALUE-STRING>");
        }
        if let Some(map) = comments_map
            && let Some(remarks) = map.get(&req.id)
            && !remarks.is_empty()
        {
            out.push_str("\n            <ATTRIBUTE-VALUE-STRING THE-VALUE=\"");
            out.push_str(&escape_xml(remarks));
            out.push_str("\"><DEFINITION><ATTRIBUTE-DEFINITION-STRING-REF>ad-remarks</ATTRIBUTE-DEFINITION-STRING-REF></DEFINITION></ATTRIBUTE-VALUE-STRING>");
        }
        if !attachments.is_empty() {
            let names = attachments
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            out.push_str("\n            <ATTRIBUTE-VALUE-STRING THE-VALUE=\"");
            out.push_str(&escape_xml(&names));
            out.push_str("\"><DEFINITION><ATTRIBUTE-DEFINITION-STRING-REF>ad-attachments</ATTRIBUTE-DEFINITION-STRING-REF></DEFINITION></ATTRIBUTE-VALUE-STRING>");
        }
        out.push_str("\n          </VALUES>");
        out.push_str(
            "\n          <TYPE><SPEC-OBJECT-TYPE-REF>sot-req</SPEC-OBJECT-TYPE-REF></TYPE>",
        );
        out.push_str("\n        </SPEC-OBJECT>");
    }
    out.push_str("\n      </SPEC-OBJECTS>");

    // Spec relations (parent-child)
    out.push_str("\n      <SPEC-RELATIONS>");
    for req in requirements {
        if let Some(parent_id) = parent_map.get(&req.id) {
            let sr_id = format!("sr-{}-{}", req.id, parent_id);
            out.push_str("\n        <SPEC-RELATION IDENTIFIER=\"");
            out.push_str(&escape_xml(&sr_id));
            out.push_str("\" LAST-CHANGE=\"");
            out.push_str(&req_timestamp(req));
            out.push_str("\" LONG-NAME=\"parent\">");
            out.push_str("\n          <SOURCE><SPEC-OBJECT-REF>so-");
            out.push_str(&req.id.to_string());
            out.push_str("</SPEC-OBJECT-REF></SOURCE>");
            out.push_str("\n          <TARGET><SPEC-OBJECT-REF>so-");
            out.push_str(&parent_id.to_string());
            out.push_str("</SPEC-OBJECT-REF></TARGET>");
            out.push_str(
                "\n          <TYPE><SPEC-RELATION-TYPE-REF>srt-parent</SPEC-RELATION-TYPE-REF></TYPE>",
            );
            out.push_str("\n        </SPEC-RELATION>");
        }
    }
    out.push_str("\n      </SPEC-RELATIONS>");

    // One specification preserving the parent-child tree.
    out.push_str("\n      <SPECIFICATIONS>");
    out.push_str(&format!(
        "\n        <SPECIFICATION IDENTIFIER=\"spec-main\" LAST-CHANGE=\"{generated_at}\" LONG-NAME=\""
    ));
    out.push_str(&escape_xml(project_name));
    out.push_str("\">");
    out.push_str(
        "\n          <TYPE><SPECIFICATION-TYPE-REF>st-document</SPECIFICATION-TYPE-REF></TYPE>",
    );
    out.push_str("\n          <CHILDREN>");

    let by_id: HashMap<i32, &Requirement> = requirements.iter().map(|req| (req.id, req)).collect();
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    let mut child_ids = HashSet::new();
    for (&child, &parent) in parent_map {
        if by_id.contains_key(&child) && by_id.contains_key(&parent) && child != parent {
            children.entry(parent).or_default().push(child);
            child_ids.insert(child);
        }
    }
    for ids in children.values_mut() {
        ids.sort_unstable();
    }
    let mut roots: Vec<i32> = requirements
        .iter()
        .map(|req| req.id)
        .filter(|id| !child_ids.contains(id))
        .collect();
    roots.sort_unstable();
    let mut visited = HashSet::new();
    for root in roots {
        write_hierarchy(
            &mut out,
            root,
            &by_id,
            &children,
            &mut visited,
            "            ",
        );
    }
    // Malformed/cyclic internal parent data must not omit requirements.
    for req in requirements {
        if !visited.contains(&req.id) {
            write_hierarchy(
                &mut out,
                req.id,
                &by_id,
                &children,
                &mut visited,
                "            ",
            );
        }
    }
    out.push_str("\n          </CHILDREN>");
    out.push_str("\n        </SPECIFICATION>");
    out.push_str("\n      </SPECIFICATIONS>");

    out.push_str("\n    </REQ-IF-CONTENT>");
    out.push_str("\n  </CORE-CONTENT>");
    out.push_str("\n</REQ-IF>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn requirement(id: i32, title: &str, reference: &str) -> Requirement {
        let timestamp = NaiveDate::from_ymd_opt(2026, 9, 19)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        Requirement {
            id,
            current_version_id: Some(id),
            same_as_current: None,
            title: title.into(),
            description: format!("{title} body"),
            status_id: 1,
            author_id: 1,
            reviewer_id: 1,
            reference_code: reference.into(),
            category_id: 1,
            parent_id: None,
            creation_date: timestamp,
            update_date: timestamp,
            deadline_date: None,
            applicability_id: 1,
            justification: None,
            project_id: 1,
            approval_state: "draft".into(),
            approved_by: None,
            approved_at: None,
            custom_fields: None,
        }
    }

    #[test]
    fn export_uses_reqif_schema_shapes_and_nested_hierarchy() {
        let requirements = vec![
            requirement(1, "Parent", "REQ-001"),
            requirement(2, "Child", "REQ-002"),
        ];
        let xml = to_reqif(
            "Project",
            &requirements,
            &HashMap::from([(2, 1)]),
            None,
            Some(&HashMap::from([(
                1,
                vec![
                    attachment("spec.pdf", "application/pdf", None),
                    attachment("plot.png", "image/png", None),
                ],
            )])),
        );

        assert!(xml.contains("<REQ-IF-HEADER IDENTIFIER=\"header-marreq\">"));
        assert!(xml.contains("<REQ-IF-VERSION>1.0</REQ-IF-VERSION>"));
        assert!(xml.contains(
            "<TYPE><DATATYPE-DEFINITION-STRING-REF>dt-string</DATATYPE-DEFINITION-STRING-REF></TYPE>"
        ));
        assert!(
            xml.contains(
                "<TYPE><SPECIFICATION-TYPE-REF>st-document</SPECIFICATION-TYPE-REF></TYPE>"
            )
        );
        assert!(xml.contains("<SOURCE><SPEC-OBJECT-REF>so-2</SPEC-OBJECT-REF></SOURCE>"));
        let parent_pos = xml.find("IDENTIFIER=\"sh-1\"").unwrap();
        let child_pos = xml.find("IDENTIFIER=\"sh-2\"").unwrap();
        assert!(child_pos > parent_pos);
        assert!(!xml.contains(" TYPE=\"sot-req\""));
        assert!(!xml.contains(" DEFINITION=\"ad-"));
        assert!(xml.contains("<ATTRIBUTE-DEFINITION-STRING IDENTIFIER=\"ad-attachments\""));
        assert!(xml.contains("<ATTRIBUTE-VALUE-STRING THE-VALUE=\"spec.pdf; plot.png\"><DEFINITION><ATTRIBUTE-DEFINITION-STRING-REF>ad-attachments</ATTRIBUTE-DEFINITION-STRING-REF>"));
        let doc = crate::reqif::import::parse_reqif(xml.as_bytes()).expect("parse own export");
        let names = doc
            .objects
            .iter()
            .find(|o| o.id == "so-1")
            .and_then(|o| o.attributes.get("Attachments"))
            .cloned();
        assert_eq!(names.as_deref(), Some("spec.pdf; plot.png"));
        // Without archive paths nothing is linked from the statement.
        assert!(!xml.contains("xhtml:object"));
    }

    #[test]
    fn control_characters_do_not_break_the_document() {
        let mut req = requirement(1, "Ther\u{b}mal \u{1}limit", "REQ-001");
        req.description = "Keep\u{c} below\u{0} 40\u{fffe} °C.\n\tAlways.".into();
        req.justification = Some("Copied\u{1f} from a PDF".into());
        let xml = to_reqif("Pro\u{8}ject", &[req], &HashMap::new(), None, None);

        let invalid = |c: char| {
            (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')
        };
        assert!(!xml.contains(invalid));
        let doc = crate::reqif::import::parse_reqif(xml.as_bytes()).expect("parse own export");
        let title = doc.objects[0].attributes.get("Title");
        assert_eq!(title.map(String::as_str), Some("Thermal limit"));
    }

    fn attachment(name: &str, content_type: &str, path: Option<&str>) -> ExportAttachment {
        ExportAttachment {
            name: name.into(),
            content_type: content_type.into(),
            path: path.map(Into::into),
        }
    }

    #[test]
    fn archived_attachments_are_linked_from_the_statement_and_skipped_on_reimport() {
        let mut req = requirement(1, "Thermal", "REQ-THM-001");
        req.description = "The radiator shall reject **40 W**.".into();
        let attachments = HashMap::from([(
            1,
            vec![
                attachment(
                    "TVAC report.pdf",
                    "application/pdf",
                    Some("files/7/TVAC report.pdf"),
                ),
                attachment("plot <1>.png", "image/png", Some("files/8/plot <1>.png")),
            ],
        )]);
        let xml = to_reqif("Project", &[req], &HashMap::new(), None, Some(&attachments));

        let image = "<xhtml:object class=\"marreq-attachment\" data=\"files/8/plot%20%3C1%3E.png\" type=\"image/png\">plot &lt;1&gt;.png</xhtml:object>";
        let pdf = "<xhtml:object class=\"marreq-attachment\" data=\"files/7/TVAC%20report.pdf\" type=\"application/pdf\">TVAC report.pdf</xhtml:object>";
        assert!(xml.contains(image), "{xml}");
        assert!(xml.contains(pdf), "{xml}");
        assert!(xml.find(image) < xml.find(pdf), "images come first");
        assert!(xml.contains("TVAC report.pdf</xhtml:object></xhtml:p></xhtml:div></THE-VALUE>"));

        let doc = crate::reqif::import::parse_reqif(xml.as_bytes()).expect("parse own export");
        let obj = &doc.objects[0];
        assert_eq!(
            obj.object_refs
                .iter()
                .map(|r| r.data.as_str())
                .collect::<Vec<_>>(),
            ["files/8/plot%20%3C1%3E.png", "files/7/TVAC%20report.pdf"]
        );
        // The file names are not pasted back into the statement.
        let statement = obj.attributes.get("Statement").cloned().unwrap_or_default();
        assert_eq!(statement, "The radiator shall reject **40 W**.");
    }

    #[test]
    fn statement_is_exported_as_xhtml_and_round_trips_markdown() {
        let mut formatted = requirement(1, "Power modes", "REQ-PWR-001");
        formatted.description =
            "The EPS shall support **three** modes:\n1. Off\n2. Safe <3\n3. Nominal\n\nSee [ICD](https://icd.test/eps?x=1&y=2).".into();
        let mut plain = requirement(2, "Plain", "REQ-PWR-002");
        plain.title = "R&D \"lab\" <bench>".into();
        plain.justification = Some("Line one\n\tLine two".into());
        let xml = to_reqif(
            "Project",
            &[formatted.clone(), plain],
            &HashMap::new(),
            None,
            None,
        );

        assert!(xml.contains("xmlns:xhtml=\"http://www.w3.org/1999/xhtml\""));
        assert!(xml.contains("<DATATYPE-DEFINITION-XHTML IDENTIFIER=\"dt-xhtml\""));
        assert!(xml.contains("<ATTRIBUTE-DEFINITION-XHTML IDENTIFIER=\"ad-statement\""));
        assert!(xml.contains("<xhtml:ol><xhtml:li>Off</xhtml:li><xhtml:li>Safe &lt;3</xhtml:li>"));
        assert!(!xml.contains("ATTRIBUTE-VALUE-STRING THE-VALUE=\"The EPS"));

        let doc = crate::reqif::import::parse_reqif(xml.as_bytes()).expect("parse own export");
        let statement = |id: &str| {
            doc.objects
                .iter()
                .find(|o| o.id == id)
                .and_then(|o| o.attributes.get("Statement"))
                .cloned()
                .unwrap_or_default()
        };
        // Same document; the importer puts a blank line between a paragraph and a list.
        assert_eq!(
            crate::rich_text::parse(&statement("so-1")),
            crate::rich_text::parse(&formatted.description)
        );
        assert!(statement("so-1").contains("Safe <3"));
        assert!(statement("so-1").contains("[ICD](https://icd.test/eps?x=1&y=2)"));
        assert_eq!(statement("so-2"), "Plain body");
        // STRING attribute values are unescaped on import.
        let title = doc
            .objects
            .iter()
            .find(|o| o.id == "so-2")
            .and_then(|o| o.attributes.get("Title"))
            .cloned();
        assert_eq!(title.as_deref(), Some("R&D \"lab\" <bench>"));
        // Line breaks in STRING values survive XML attribute normalization.
        let rationale = doc
            .objects
            .iter()
            .find(|o| o.id == "so-2")
            .and_then(|o| o.attributes.get("Rationale"))
            .cloned();
        assert_eq!(rationale.as_deref(), Some("Line one\n\tLine two"));
    }
}
