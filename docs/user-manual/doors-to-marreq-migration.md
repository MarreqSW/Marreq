# Migrating from IBM DOORS to Marreq

This guide is for teams familiar with **IBM DOORS** (DOORS Classic or DOORS Next Generation) who want to move to **Marreq**. It compares concepts and workflows between the two tools and gives a step-by-step migration path using ReqIF and Excel.

---

## Introduction

**Marreq** (Requirement Manager) is a web-based requirements and test management system. It provides hierarchical requirements, version history, comments, approval workflow, requirement–test traceability, immutable baselines, and ReqIF 1.2 import/export—all self-hosted, with no per-seat licensing.

If you are moving from DOORS, you can expect:

- **Familiar ideas**: Projects, requirements, attributes, baselines, and ReqIF interchange.
- **Different structure**: Marreq has no “module” entity; requirements live in projects. Traceability is centered on requirement–test links and parent/child hierarchy.
- **Practical migration**: Export from DOORS as ReqIF 1.2 (or Excel), create a Marreq project, import, then verify and optionally re-establish traceability and create baselines.

For day-to-day use of Marreq after migration, see the [User Manual](user-manual.md) and [Typical Workflow](workflow.md).

---

## Concept mapping: DOORS vs Marreq

The following diagram and table show how DOORS concepts map to Marreq.

```mermaid
flowchart LR
  subgraph doors [DOORS]
    M[Module]
    O[Object / Requirement]
    A[Attributes]
    L[Links]
    B[Baseline]
  end
  subgraph marreq [Marreq]
    P[Project]
    R[Requirement + Versions]
    C[Categories / Applicability / Custom fields]
    T[Traceability matrix req-test]
    B2[Baseline]
  end
  M --> P
  O --> R
  A --> C
  L --> T
  B --> B2
```

| DOORS concept | Marreq equivalent | Notes |
|---------------|--------------------|--------|
| **Project / Folder** | **Project** | Marreq has a single top-level “project”; there are no nested folders. One DOORS project (or set of formal modules) often maps to one Marreq project. |
| **Formal module** | **Project** (or one set of requirements in a project) | Marreq has no separate “module” entity; requirements belong directly to a project. You can map one DOORS module to one Marreq project, or merge several modules into one project. |
| **Object / requirement** | **Requirement** (with **versions**) | Marreq stores the current content plus full history as immutable versions; DOORS object history maps to this version history. |
| **Attributes** | **Category**, **Applicability**, **Status**, **Custom fields** | Map DOORS attributes (e.g. Status, Type, Safety) to Marreq’s category, applicability, requirement status, and project custom fields. Configure these in the project before or after import. |
| **Links (in-module / cross-module)** | **Traceability matrix** (requirement–test) and **parent/child** requirement hierarchy | Marreq emphasizes requirement–test traceability and parent/child links. DOORS “satisfied by” / “verifies” style links map to the matrix; structural links can map to parent/child. |
| **Module baseline** | **Project baseline** | Both are immutable. A Marreq baseline is a snapshot of requirement versions and the traceability matrix at a point in time. |
| **ReqIF export** | **ReqIF 1.2 export** (current or from baseline) | ReqIF is the preferred interchange format for migrating from DOORS to Marreq. |

---

## Workflow comparison

| Workflow | DOORS (typical) | Marreq (equivalent) |
|----------|------------------|----------------------|
| **Authoring** | Create and edit objects in modules; set attributes. | Create and edit requirements in a project; set category, applicability, status, verification; optionally set parent requirement. See [User Manual §4 Requirements](user-manual.md#4-requirements). |
| **Review / approval** | DOORS: change requests, reviews; DNG: lifecycle states. | Marreq: a configurable workflow per project, by default Draft → In review → Approved → Verified, with **Move to…** on the requirement page (and comments). See [Workflow §4 Review and approve](workflow.md#4-review-and-approve-requirements). |
| **Linking / traceability** | Create links between objects (or to test artifacts in DNG). | Link each verification (test) to the requirements it verifies on the verification's edit page; the requirement page lists them in its “Verification” tab, and **Traceability › Matrix** and Reports show coverage. See [User Manual §5 Test Management](user-manual.md#5-test-management-verifications) and [§6 Traceability](user-manual.md#6-traceability). |
| **Baselines** | Create module (or stream) baseline; immutable. | Create a **project baseline** (Baselines → Create baseline); immutable; export as ReqIF or use “Diff vs current” on requirements. See [User Manual §7 Baselines](user-manual.md#7-baselines). |
| **Export** | ReqIF, CSV, PDF, etc. | ReqIF 1.2 (current or from baseline), Excel (requirements, matrix, tests), PDF reports. See [User Manual §9 Reports & Export](user-manual.md#9-reports--export). |
| **Import** | ReqIF, CSV into module/project. | **Import ReqIF** or **Import Excel** into a project; for Excel, map columns to Marreq fields. See [User Manual §10 Import](user-manual.md#10-import). |

**Authoring:** In DOORS you work in modules and set object attributes. In Marreq you work in a project: each requirement has title, statement, rationale, category, applicability, status, verification methods, and optional parent. Version history is automatic on edit.

**Review and approval:** each Marreq project has its own workflow of states and allowed moves, which you can adapt to your DOORS lifecycle (see [User Manual §8.1](user-manual.md#81-requirement-workflow)). **Project reviewers** approve, and a project can keep authors from approving their own versions.

**Traceability:** Marreq links requirements to verifications (tests); the requirement detail page lists them with their status in its “Verification” tab, and the Traceability › Matrix tab shows the whole grid. Coverage (requirements without tests, tests without requirements) appears in Reports. This is the main place to re-create traceability after migration if it was not carried over in ReqIF.

**Baselines:** As in DOORS, baselines are immutable. In Marreq you create a project baseline at a milestone, then can export it as ReqIF or compare individual requirements to the current version via “Diff vs current.”

---

## Migration path

1. **Export from DOORS**
   - Prefer **ReqIF 1.2** if your DOORS version supports it (preserves structure, attributes, and hierarchy where supported).
   - Otherwise export to **Excel or CSV** with columns you can map to Marreq (e.g. title, description, id, status, parent).

2. **Prepare Marreq**
   - Create a **project** in Marreq (Projects → New project, or see [User Manual §3 Projects](user-manual.md#3-projects)).
   - Optionally configure **categories**, **applicability**, and **requirement statuses** to match your DOORS attributes (see [User Manual §8](user-manual.md#8-categories-applicability--verification)).
   - Decide mapping: one Marreq project per DOORS module, or one project per DOORS project with multiple modules merged.

3. **Import into Marreq**
   - **ReqIF**: Open the project, then **Project settings › Import** (or **Create → Import**); upload the `.reqif` file (or a `.reqifz` archive with attachments) and select **Import ReqIF**. See [User Manual §10.2 Importing ReqIF](user-manual.md#102-importing-reqif).
   - **Excel**: In **Project settings › Import**, upload the file, map columns to Marreq fields (title, description, reference, status, category, etc.), then import. See [User Manual §10.1 Importing from Excel or CSV](user-manual.md#101-importing-from-excel-or-csv).

4. **Verify and refine**
   - Check the **Requirements** list (card/table/tree) and requirement detail pages.
   - Confirm hierarchy (parent/child) and attributes (category, applicability, status). Edit requirements or adjust project configuration as needed.

5. **Re-establish traceability**
   - If requirement–test (or requirement–requirement) traceability was not brought in via ReqIF/Excel, create **verifications** in Marreq and tick the requirements each one verifies on its create or edit page (or import a **Matrix links** spreadsheet). See [User Manual §5 Test Management](user-manual.md#5-test-management-verifications) and [§6 Traceability](user-manual.md#6-traceability).

6. **Baselines and export**
   - Create a **baseline** for the migrated state (Baselines → Create baseline). Use **Export ReqIF** (from baseline) or Excel/PDF for audits. See [User Manual §7 Baselines](user-manual.md#7-baselines) and [§9 Reports & Export](user-manual.md#9-reports--export).

For the full Marreq workflow (including project setup and configuration), see [Workflow](workflow.md).

---

## Where Marreq differs

- **No “module” entity**: Only projects and requirements. Multiple DOORS modules become one or more Marreq projects (or one project with all requirements).
- **Web-only**: No thick client; use a browser. Optional REST API and MCP for integration.
- **Built-in test management**: Tests and requirement–test traceability are first-class; DOORS often relies on external test tools or DNG test artifacts.
- **Approval workflow**: Explicit Draft / Reviewed / Approved with comments; different from DOORS change requests or DNG lifecycle.
- **ReqIF scope**: Marreq’s ReqIF 1.2 support focuses on requirements and comments (as Remarks). Traceability in ReqIF may be partial; document what your DOORS export includes and what you may need to re-link in Marreq.

---

## References

- [User Manual](user-manual.md) — Full Marreq usage: projects, requirements, test management, matrix, baselines, categories, reports, export/import, profile, administration.
- [Typical Workflow with Marreq](workflow.md) — End-to-end workflow from project setup through baselines and export.
- [User Manual §4 Requirements](user-manual.md#4-requirements) — Requirements list, detail, create, edit, versions, comments, approval.
- [User Manual §6 Traceability](user-manual.md#6-traceability) — Linking requirements to tests and coverage.
- [User Manual §7 Baselines](user-manual.md#7-baselines) — Creating baselines and exporting as ReqIF.
- [User Manual §9 Reports & Export](user-manual.md#9-reports--export) — Excel and ReqIF export options.
- [User Manual §10 Import](user-manual.md#10-import) — Import ReqIF and Import Excel.
