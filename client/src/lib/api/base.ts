import { PUBLIC_APP_URL } from '$app/env/public';

/**
 * Base URL of the browser-facing API.
 *
 * Everything under this prefix is cookie-authenticated and meant for the web
 * client only.
 */
export const API_BASE = `${PUBLIC_APP_URL}/app/api`;
