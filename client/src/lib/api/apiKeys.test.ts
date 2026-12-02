import { afterEach, describe, expect, it, vi } from 'vitest';
import {
	ApiKeyApiError,
	ApiKeyActivityListSchema,
	ApiKeySchema,
	createApiKey,
	deleteApiKey,
	disableApiKey,
	fetchApiKeyActivity,
	listApiKeys
} from './apiKeys';

const response = (status: number, body: unknown = null): Response =>
	({
		ok: status >= 200 && status < 300,
		status,
		json: async () => body
	}) as unknown as Response;

const apiKey = {
	id: 'key-1',
	name: 'test key',
	permission: 'write',
	display: 'abc***xyz',
	expire_at: '2026-01-01T00:00:00Z',
	disabled_at: null
};

describe('api key schemas', () => {
	it('parses a listed key, including null expiry and disabled timestamps', () => {
		const parsed = ApiKeySchema.parse(apiKey);
		expect(parsed.permission).toBe('write');
		expect(parsed.disabled_at).toBeNull();

		expect(
			ApiKeySchema.parse({ ...apiKey, expire_at: null, disabled_at: '2026-01-02T00:00:00Z' })
		).toMatchObject({ expire_at: null, disabled_at: '2026-01-02T00:00:00Z' });
	});

	it('rejects unknown permissions', () => {
		expect(() => ApiKeySchema.parse({ ...apiKey, permission: 'admin' })).toThrow();
	});

	it('parses activity entries', () => {
		expect(
			ApiKeyActivityListSchema.parse([
				{ activity: 'updated activity a1', timestamp: '2026-01-01T00:00:00Z' }
			])
		).toHaveLength(1);
	});
});

describe('api keys api', () => {
	afterEach(() => {
		vi.unstubAllGlobals();
	});

	it('lists keys', async () => {
		const fetchMock = vi.fn().mockResolvedValue(response(200, [apiKey]));
		vi.stubGlobal('fetch', fetchMock);

		await expect(listApiKeys()).resolves.toEqual([apiKey]);
		expect(fetchMock).toHaveBeenCalledWith(
			expect.stringContaining('/app/api/account/api-keys'),
			expect.objectContaining({ method: 'GET' })
		);
	});

	it('throws an ApiKeyApiError carrying the status on failure', async () => {
		vi.stubGlobal('fetch', vi.fn().mockResolvedValue(response(401)));

		await expect(listApiKeys()).rejects.toBeInstanceOf(ApiKeyApiError);
		await expect(listApiKeys()).rejects.toMatchObject({ status: 401 });
	});

	it('creates a key with an optional lifetime', async () => {
		const created = { ...apiKey, disabled_at: undefined, value: 'act_raw' };
		const fetchMock = vi
			.fn()
			.mockResolvedValueOnce(response(201, created))
			.mockResolvedValueOnce(response(201, { ...created, expire_at: null }));
		vi.stubGlobal('fetch', fetchMock);

		await createApiKey('test key', 'write', 3600);
		await createApiKey('test key', 'read', null);

		expect(fetchMock.mock.calls[0][1]).toMatchObject({
			method: 'POST',
			body: JSON.stringify({ name: 'test key', permission: 'write', duration_seconds: 3600 })
		});
		expect(fetchMock.mock.calls[1][1]).toMatchObject({
			method: 'POST',
			body: JSON.stringify({ name: 'test key', permission: 'read' })
		});
	});

	it('targets the disable, delete and activity paths', async () => {
		const fetchMock = vi
			.fn()
			.mockResolvedValueOnce(response(204))
			.mockResolvedValueOnce(response(204))
			.mockResolvedValueOnce(response(200, []));
		vi.stubGlobal('fetch', fetchMock);

		await disableApiKey('key/1');
		await deleteApiKey('key/1');
		await fetchApiKeyActivity('key/1');

		const calls = fetchMock.mock.calls;
		expect(calls[0][0]).toContain('/app/api/account/api-keys/key%2F1/disable');
		expect(calls[1][0]).toContain('/app/api/account/api-keys/key%2F1');
		expect(calls[1][1]).toMatchObject({ method: 'DELETE' });
		expect(calls[2][0]).toContain('/app/api/account/api-keys/key%2F1/activity');
	});
});
