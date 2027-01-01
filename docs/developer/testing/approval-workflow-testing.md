# Testing the requirement version approval workflow

This guide explains how to test the **approval workflow** for requirement versions as a user. The feature is exposed via the **REST API** and in the React UI where enabled. Use the API (e.g. curl or browser DevTools) after logging in when testing headlessly.

## What the feature does

- Each **requirement version** has an **approval state**: `draft` → `reviewed` → `approved`.
- **Transitions**: only `draft`→`reviewed` and `reviewed`→`approved` are allowed (no backwards steps).
- **Who can transition approval / change requirement status**: users listed in **`project_reviewers`** for that project (see `GET/PUT /api/projects/<project_id>/reviewers`). Once that list is **non-empty**, explicit membership is required: being a site admin does **not** bypass it. The old rule “Owner or Manager role only” is replaced by this reviewer list (roles still control other permissions such as **Edit requirements**). If the reviewer list is **empty**, only site admins can perform those transitions until someone with **Manage members** adds reviewers.
- **Baselines**: when you create a baseline, **all** requirements in the project are included (current version snapshot). Approval state is tracked for workflow/reporting but does not filter baseline contents.

- **Requirement workflow**: new projects have one enabled. Approval then follows the state: the approval call becomes the one move from the current state to a state with that approval, and answers **422** when there is none or several. The default workflow has no *reviewed* state, so steps 2 and 3 below need a project without the workflow. To test the workflow itself, use `GET .../requirements/{id}/transitions` and `POST .../transition`; see the [HTTP API contract](../http-api-contract.md).
- **Authors and approval**: a project can keep authors from approving their own versions (`PUT /api/projects/<id>/approval-policy`, body `{"author_cannot_approve": true}`). The author and whoever wrote the version then get **403** when they approve it, site administrators included.

## Prerequisites

1. **App and DB running**  
  - Database set up (e.g. `./marreq-core/scripts/db_setup.sh --seed`)
   - App: `MARREQ_ALLOW_DEMO_CREDENTIALS=true cargo run -p marreq-server` (or your usual run)

2. **Logged-in session**  
   - Open http://localhost:8000 (or your base URL) and log in (e.g. **alice** / **ChangeMe123!**).  
   - You need a user that appears in **`GET /api/projects/<id>/reviewers`** for that project (or a site **admin**, only while the project has no reviewers). After migrations, Admin/Reviewer roles are **seeded** into `project_reviewers`; adjust with `PUT /api/projects/<id>/reviewers` and body `{"user_ids":[...]}` if your test user is not listed.

## Step 1: Get requirement and version IDs

List requirements (optional, to see `approval_state` and `current_version_id`):

```bash
curl -s -b cookies.txt -c cookies.txt \
  'http://localhost:8000/api/requirements' | jq '.[0] | {id, current_version_id, approval_state}'
```

List versions for a specific requirement (replace `REQ_ID` with the requirement id, e.g. `1`):

```bash
curl -s -b cookies.txt \
  'http://localhost:8000/api/requirements/REQ_ID/versions' | jq '.[0] | {id, requirement_id, approval_state}'
```

Example: for requirement `1`, you might get `version_id = 1`. Use that `requirement_id` and `version_id` in the next steps.

**Getting a session cookie (cookies.txt)**  
- Log in once in the browser, then in DevTools → Application → Cookies copy the session cookie name and value, and create `cookies.txt` in Netscape format, e.g.:

  ```text
  # Netscape HTTP Cookie File
  localhost	FALSE	/	FALSE	0	marreq_session	<value-from-browser>
  ```

  Or use the browser’s “Copy as cURL” for a request after login and reuse the `Cookie` header in curl with `-H "Cookie: ..."`.

## Step 2: Set version to “reviewed”

Only a **project reviewer** can call this (a site **admin** only while the project has no reviewers). Replace `REQ_ID` and `VERSION_ID` (e.g. `1` and `1`):

```bash
curl -s -X PUT -b cookies.txt \
  -H 'Content-Type: application/json' \
  -d '{"state":"reviewed"}' \
  'http://localhost:8000/api/requirements/REQ_ID/versions/VERSION_ID/approval' | jq .
```

You should get back the updated version JSON with `"approval_state": "reviewed"` and `approved_by`/`approved_at` still null.

## Step 3: Set version to “approved”

Same endpoint, different state:

```bash
curl -s -X PUT -b cookies.txt \
  -H 'Content-Type: application/json' \
  -d '{"state":"approved"}' \
  'http://localhost:8000/api/requirements/REQ_ID/versions/VERSION_ID/approval' | jq .
```

Response should show `"approval_state": "approved"` and `approved_by` / `approved_at` set.

## Step 4: Verify baselines include requirements

1. **Create a baseline** (project 2 example):

   ```bash
   curl -s -X POST -b cookies.txt \
     -H 'Content-Type: application/json' \
     -d '{"name":"Test baseline","description":"After approval"}' \
     'http://localhost:8000/api/projects/2/baselines' | jq .
   ```

2. **Get baseline requirements** (use the returned `id` as `BASELINE_ID`):

   ```bash
   curl -s -b cookies.txt \
     "http://localhost:8000/api/projects/2/baselines/BASELINE_ID/requirements" | jq 'length'
   ```

   - The baseline includes **all** requirements in the project (current version at creation time). The count should match the number of requirements in the project.
   - Each requirement in the response includes its `approval_state` (draft, reviewed, or approved) and optional `approved_by` / `approved_at`.

## Step 5: Test authorization (optional)

- Log in as a **Contributor** or **Viewer** (e.g. **eng_jones** or **qa_wilson** for project 1).  
- Call the same `PUT .../approval` with `"state":"reviewed"`.  
- You should get **403 Forbidden**, unless the user is on the project reviewer list.
- Turn on `author_cannot_approve`, then approve as the author of a reviewed version: **403**. Another reviewer can approve it.

## Step 6: Test invalid transitions (optional)

- With an **approved** version, try:

  ```bash
  curl -s -X PUT -b cookies.txt \
    -H 'Content-Type: application/json' \
    -d '{"state":"reviewed"}' \
    'http://localhost:8000/api/requirements/REQ_ID/versions/VERSION_ID/approval'
  ```

  You should get **400** (or equivalent) because going back from `approved` to `reviewed` is not allowed.

- Try `"state":"draft"` or `"state":"invalid"`: should be rejected (invalid state or invalid transition).

## Quick reference

| Item | Value |
|------|--------|
| Endpoint | `PUT /api/requirements/<req_id>/versions/<version_id>/approval` |
| Body | `{"state": "reviewed"}` or `{"state": "approved"}` |
| Auth | Session cookie (log in via web UI first) |
| Who | Project reviewers; site administrators only while the list is empty |
| Approval rule | With `author_cannot_approve`, not the author or writer of the version |
| Transitions | draft → reviewed → approved only |
| Baselines | Include all project requirements (current version snapshot) |

## In the UI

- The requirement page shows the approval of the current version, with **Move to…** when the project has a workflow, or **Mark as Reviewed** and **Approve Requirement** when it does not.
- The approval rule and the reviewer list are on **Project settings › Members & reviewers**; the workflow is on **Project settings › Catalog › Workflow**.
- `GET /api/requirements/<id>/versions` returns each version with its `approval_state`, `approved_by` and `approved_at`.
