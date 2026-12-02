import * as z from 'zod';
import { API_BASE } from './base';

// =============================================================================
// Schemas
// =============================================================================

export const ApiPermissionSchema = z.enum(['read', 'write', 'delete']);

/** A key as returned by `GET /app/api/account/api-keys`. The raw value is never included. */
export const ApiKeySchema = z.object({
	id: z.string(),
	name: z.string(),
	permission: ApiPermissionSchema,
	display: z.string(),
	expire_at: z.iso.datetime({ offset: true }).nullable(),
	disabled_at: z.iso.datetime({ offset: true }).nullable()
});

/** Creation response: the raw `value` is returned only once on creation and never listed again. */
export const CreatedApiKeySchema = z.object({
	id: z.string(),
	name: z.string(),
	permission: ApiPermissionSchema,
	value: z.string(),
	display: z.string(),
	expire_at: z.iso.datetime({ offset: true }).nullable()
});

export const ApiKeyActivitySchema = z.object({
	activity: z.string(),
	timestamp: z.iso.datetime({ offset: true })
});

export const ApiKeyActivityListSchema = z.array(ApiKeyActivitySchema);

// =============================================================================
// Types
// =============================================================================

export type ApiPermission = z.infer<typeof ApiPermissionSchema>;
export type ApiKey = z.infer<typeof ApiKeySchema>;
export type CreatedApiKey = z.infer<typeof CreatedApiKeySchema>;
export type ApiKeyActivity = z.infer<typeof ApiKeyActivitySchema>;

/** Carries the HTTP status of a failed API-key request so callers can branch on it. */
export class ApiKeyApiError extends Error {
	constructor(readonly status: number) {
		super(`API key request failed (status ${status})`);
	}
}

// =============================================================================
// API Functions
// =============================================================================

const apiKeyFetch = (path: string, init: RequestInit): Promise<Response> =>
	fetch(`${API_BASE}${path}`, { credentials: 'include', mode: 'cors', ...init });

const get = (path: string): Promise<Response> => apiKeyFetch(path, { method: 'GET' });

const postJson = (path: string, body: object): Promise<Response> =>
	apiKeyFetch(path, {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(body)
	});

const ensureOk = (res: Response): Response => {
	if (!res.ok) {
		throw new ApiKeyApiError(res.status);
	}
	return res;
};

const keyPath = (keyId: string): string => `/account/api-keys/${encodeURIComponent(keyId)}`;

export const listApiKeys = async (): Promise<ApiKey[]> => {
	const res = ensureOk(await get('/account/api-keys'));
	return z.array(ApiKeySchema).parse(await res.json());
};

/**
 * Creates a new API key. `durationSeconds` is the lifetime of the key; pass `null` for a key
 * without expiration. The returned key contains the raw `value`, shown only once.
 */
export const createApiKey = async (
	name: string,
	permission: ApiPermission,
	durationSeconds: number | null
): Promise<CreatedApiKey> => {
	const body = {
		name,
		permission,
		...(durationSeconds === null ? {} : { duration_seconds: durationSeconds })
	};
	const res = ensureOk(await postJson('/account/api-keys', body));
	return CreatedApiKeySchema.parse(await res.json());
};

export const disableApiKey = async (keyId: string): Promise<void> => {
	ensureOk(await postJson(`${keyPath(keyId)}/disable`, {}));
};

export const deleteApiKey = async (keyId: string): Promise<void> => {
	ensureOk(await apiKeyFetch(keyPath(keyId), { method: 'DELETE' }));
};

export const fetchApiKey = async (keyId: string): Promise<ApiKey> => {
	const res = ensureOk(await get(`${keyPath(keyId)}`));
	return ApiKeySchema.parse(await res.json());
};

export const fetchApiKeyActivity = async (keyId: string): Promise<ApiKeyActivity[]> => {
	const res = ensureOk(await get(`${keyPath(keyId)}/activity`));
	return ApiKeyActivityListSchema.parse(await res.json());
};
