// Lightweight fuzzy matching for pickers. A query matches when its characters
// appear in order in the text (case-insensitive), so "chkn" finds "chicken".
// Plain substring hits always outrank scattered subsequence hits, and hits at
// word starts or in consecutive runs score higher.

/** Score `query` against `text`. Higher is better; `null` means no match. */
export function fuzzyScore(query: string, text: string): number | null {
	const q = query.trim().toLowerCase();
	if (q === '') return 0;
	const t = text.toLowerCase();

	const at = t.indexOf(q);
	if (at !== -1) {
		// Substring: always above any subsequence score, earlier is better.
		return 10_000 - at;
	}

	let score = 0;
	let from = 0;
	let prev = -2;
	for (const ch of q) {
		const idx = t.indexOf(ch, from);
		if (idx === -1) return null;
		score += idx === prev + 1 ? 5 : 1; // consecutive run
		if (idx === 0 || t[idx - 1] === ' ') score += 3; // word start
		prev = idx;
		from = idx + 1;
	}
	return score;
}

/**
 * Filter and rank `items` by fuzzy match against `getText(item)`. An empty
 * query returns everything sorted by text. Ties fall back to alphabetical.
 */
export function fuzzyFilter<T>(
	items: readonly T[],
	query: string,
	getText: (item: T) => string,
	limit = Number.POSITIVE_INFINITY,
): T[] {
	const scored: { item: T; text: string; score: number }[] = [];
	for (const item of items) {
		const text = getText(item);
		const score = fuzzyScore(query, text);
		if (score !== null) scored.push({ item, text, score });
	}
	scored.sort((a, b) => b.score - a.score || a.text.localeCompare(b.text));
	return scored.slice(0, limit).map((s) => s.item);
}
