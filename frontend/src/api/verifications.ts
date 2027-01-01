import type {
  EntityActivityItem,
  MatrixLink,
  NewVerificationBody,
  Verification,
  VerificationMatrixPayload,
  VerificationMatrixPutBody,
  VerificationMethod,
  VerificationSnapshot,
  VerificationUpdateBody,
  VerificationVersionDiff,
} from './types';
import { fetchJson, JSON_HEADERS } from './transport';

export async function listVerifications(): Promise<Verification[]> {
  return fetchJson<Verification[]>('/api/verifications');
}

/** Verifications of one project (`ViewRequirements` on that project). */
export async function listVerificationsByProject(projectId: number): Promise<Verification[]> {
  return fetchJson<Verification[]>(`/api/projects/${projectId}/verifications`);
}

export async function listVerificationMethodsByProject(
  projectId: number,
): Promise<VerificationMethod[]> {
  return fetchJson<VerificationMethod[]>(
    `/api/projects/${projectId}/verification-methods`,
  );
}

export async function createVerification(
  body: NewVerificationBody,
  csrfToken: string,
): Promise<{ id: number }> {
  const res = await fetchJson<{ status?: string; id: number }>('/api/verifications', {
    method: 'POST',
    headers: {
      ...JSON_HEADERS,
      'X-CSRF-Token': csrfToken,
    },
    body: JSON.stringify(body),
  });
  return { id: res.id };
}

export async function getVerification(verificationId: number): Promise<Verification> {
  return fetchJson<Verification>(`/api/verifications/${verificationId}`);
}

/** Save a verification, and optionally its links, in one step. */
export async function updateVerification(
  projectId: number,
  verificationId: number,
  body: VerificationUpdateBody,
  csrfToken: string,
): Promise<Verification> {
  return fetchJson<Verification>(`/api/projects/${projectId}/verifications/${verificationId}`, {
    method: 'PUT',
    headers: {
      ...JSON_HEADERS,
      'X-CSRF-Token': csrfToken,
    },
    body: JSON.stringify(body),
  });
}

export async function updateVerificationField(
  projectId: number,
  verificationId: number,
  field: string,
  value: string,
  csrfToken: string,
): Promise<void> {
  await fetchJson(
    `/api/projects/${projectId}/verifications/${verificationId}/field`,
    {
      method: 'POST',
      headers: {
        ...JSON_HEADERS,
        'X-CSRF-Token': csrfToken,
      },
      body: JSON.stringify({ field, value }),
    },
  );
}

export async function deleteVerificationGlobally(
  verificationId: number,
  csrfToken: string,
): Promise<void> {
  await fetchJson(`/api/verifications/${verificationId}`, {
    method: 'DELETE',
    headers: {
      'X-CSRF-Token': csrfToken,
    },
  });
}

export async function listVerificationActivityByProject(
  projectId: number,
  verificationId: number,
): Promise<EntityActivityItem[]> {
  return fetchJson(`/api/projects/${projectId}/verifications/${verificationId}/activity`);
}

export async function listVerificationSnapshotsByProject(
  projectId: number,
  verificationId: number,
): Promise<VerificationSnapshot[]> {
  return fetchJson(
    `/api/projects/${projectId}/verifications/${verificationId}/snapshots`,
  );
}

export async function compareVerificationSnapshotsByProject(
  projectId: number,
  verificationId: number,
  oldSnapshotId: number,
  newSnapshotId: number,
): Promise<VerificationVersionDiff> {
  return fetchJson<VerificationVersionDiff>(
    `/api/projects/${projectId}/verifications/${verificationId}/snapshots/${oldSnapshotId}/diff/${newSnapshotId}`,
  );
}

export async function compareBaselineVerificationWithCurrent(
  projectId: number,
  baselineId: number,
  verificationId: number,
): Promise<VerificationVersionDiff> {
  return fetchJson<VerificationVersionDiff>(
    `/api/projects/${projectId}/baselines/${baselineId}/verifications/${verificationId}/diff/current`,
  );
}

export async function listMatrix(projectId: number): Promise<MatrixLink[]> {
  return fetchJson<MatrixLink[]>(`/api/projects/${projectId}/matrix`);
}

export async function getVerificationMatrix(
  projectId: number,
  verificationId: number,
): Promise<VerificationMatrixPayload> {
  return fetchJson<VerificationMatrixPayload>(
    `/api/projects/${projectId}/verifications/${verificationId}/matrix`,
  );
}

/** Replace traceability links for this verification (full list; empty array unlinks all). */
export async function putVerificationMatrix(
  projectId: number,
  verificationId: number,
  body: VerificationMatrixPutBody,
  csrfToken: string,
): Promise<VerificationMatrixPayload & { status: string }> {
  return fetchJson<VerificationMatrixPayload & { status: string }>(
    `/api/projects/${projectId}/verifications/${verificationId}/matrix`,
    {
      method: 'PUT',
      headers: {
        ...JSON_HEADERS,
        'X-CSRF-Token': csrfToken,
      },
      body: JSON.stringify(body),
    },
  );
}
