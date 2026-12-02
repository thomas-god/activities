import { resolve } from '$app/paths';
import { redirect } from '@sveltejs/kit';
import {
	ApiKeyApiError,
	fetchApiKey,
	fetchApiKeyActivity,
	fetchAuthInfo,
	type ApiKey,
	type ApiKeyActivity
} from '#lib/api/index.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({
	params,
	depends
}): Promise<
	| {
			kind: 'success';
			key: ApiKey;
			activities: ApiKeyActivity[];
	  }
	| { kind: 'error'; errorStatus: number }
> => {
	depends(`app:api-key-activity:${params.key_id}`);

	const authInfo = await fetchAuthInfo();
	if (authInfo.api_keys_enabled === false) {
		redirect(302, resolve('/settings'));
	}

	const [key, activities] = await Promise.all([
		fetchApiKey(params.key_id),
		fetchApiKeyActivity(params.key_id)
	]);

	try {
		return {
			kind: 'success',
			key,
			activities
		};
	} catch (error) {
		if (error instanceof ApiKeyApiError && error.status === 401) {
			// No session (or expired): this page is only meaningful when authenticated.
			redirect(302, resolve('/login'));
		}
		return {
			kind: 'error',
			errorStatus: error instanceof ApiKeyApiError ? error.status : 0
		};
	}
};
