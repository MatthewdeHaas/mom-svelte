import { error, redirect } from '@sveltejs/kit';

/** Shown for any 5xx. The upstream body is never sent to the browser. */
export const INTERNAL_ERROR_MESSAGE = 'internal server error';

/**
 * The message for a failed Rust response. 5xx is masked. 4xx shows the
 * Rust `message` field (`{ error, message }`), so the operator sees what to
 * fix, e.g. "recipe \"x\" has no ingredients".
 */
export async function upstreamMessage(upstream: Response): Promise<string> {
	if (upstream.status >= 500) return INTERNAL_ERROR_MESSAGE;
	const body = (await upstream.json().catch(() => null)) as { message?: unknown } | null;
	return typeof body?.message === 'string' ? body.message : 'request failed';
}

/**
 * A failed download. A browser following the link goes back to the exports
 * page, which shows the message in its error box. SvelteKit can't render the
 * error page for a `+server.ts` route, so a redirect is the only way to get
 * there. Other callers get the status and a JSON `{ message }`.
 */
export async function exportFailure(upstream: Response, request: Request): Promise<never> {
	const message = await upstreamMessage(upstream);
	if ((request.headers.get('accept') ?? '').includes('text/html')) {
		redirect(303, `/admin/exports?exportError=${encodeURIComponent(message)}`);
	}
	throw error(upstream.status, message);
}
