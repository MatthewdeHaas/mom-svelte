// Ranking and matching for the ingredient picker's fuzzy search.

import { describe, it, expect } from 'vitest';
import { fuzzyFilter, fuzzyScore } from '$lib/utils/fuzzy';

const names = [
  'Chicken breast',
  'Chickpeas',
  'Cheddar cheese',
  'Tomato paste',
  'Tomatoes, diced',
  'Olive oil',
];
const pick = (q: string) => fuzzyFilter(names, q, (n) => n);

describe('fuzzyScore', () => {
  it('empty query matches everything with score 0', () => {
    expect(fuzzyScore('', 'anything')).toBe(0);
    expect(fuzzyScore('   ', 'anything')).toBe(0);
  });

  it('returns null when characters are not all present in order', () => {
    expect(fuzzyScore('xyz', 'chicken')).toBeNull();
    expect(fuzzyScore('nekcihc', 'chicken')).toBeNull(); // reversed
  });

  it('is case-insensitive', () => {
    expect(fuzzyScore('CHICK', 'chicken breast')).not.toBeNull();
  });

  it('ranks a substring hit above a scattered subsequence hit', () => {
    const substring = fuzzyScore('chick', 'chicken')!;
    const scattered = fuzzyScore('chick', 'cabinet hidden in crock')!;
    expect(substring).toBeGreaterThan(scattered);
  });
});

describe('fuzzyFilter', () => {
  it('returns all items sorted by name for an empty query', () => {
    expect(pick('')).toEqual([...names].sort((a, b) => a.localeCompare(b)));
  });

  it('finds items from a loose abbreviation', () => {
    // "chkn" is not a substring of anything, but is a subsequence of "Chicken breast".
    expect(pick('chkn')).toEqual(['Chicken breast']);
  });

  it('puts the strongest match first', () => {
    expect(pick('tomato')[0]).toBe('Tomato paste');
    expect(pick('tomato')).toContain('Tomatoes, diced');
  });

  it('drops non-matches entirely', () => {
    expect(pick('zzz')).toEqual([]);
  });

  it('honours the limit', () => {
    expect(fuzzyFilter(names, '', (n) => n, 2)).toHaveLength(2);
  });

  it('works on objects through getText', () => {
    const items = [{ id: 'a', name: 'Olive oil' }, { id: 'b', name: 'Rice' }];
    expect(fuzzyFilter(items, 'oli', (i) => i.name).map((i) => i.id)).toEqual(['a']);
  });
});
