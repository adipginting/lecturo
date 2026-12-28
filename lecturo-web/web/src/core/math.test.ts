import { describe, expect, it } from 'vitest';
import { renderMath, splitMath } from './math';

describe('splitMath', () => {
  it('leaves plain prose alone', () => {
    const segments = splitMath('just a sentence');
    expect(segments).toEqual([{ kind: 'text', value: 'just a sentence', display: false }]);
  });

  it('splits inline and display maths', () => {
    const segments = splitMath('see \\(x^2\\) and \\[y = mx + b\\] done');
    expect(segments.map((s) => s.kind)).toEqual(['text', 'math', 'text', 'math', 'text']);
    expect(segments[1]).toEqual({ kind: 'math', value: 'x^2', display: false });
    expect(segments[3]).toEqual({ kind: 'math', value: 'y = mx + b', display: true });
  });

  it('splits $$ display maths', () => {
    const segments = splitMath('before $$\\frac{1}{2}$$ after');
    expect(segments).toEqual([
      { kind: 'text', value: 'before ', display: false },
      { kind: 'math', value: '\\frac{1}{2}', display: true },
      { kind: 'text', value: ' after', display: false },
    ]);
  });

  it('keeps money as prose', () => {
    const segments = splitMath('it costs $5 and $10 today');
    expect(segments).toHaveLength(1);
    expect(segments[0]!.kind).toBe('text');
  });

  it('accepts an inline dollar formula', () => {
    const segments = splitMath('so $x_i = 2$ holds');
    expect(segments.some((s) => s.kind === 'math' && s.value === 'x_i = 2')).toBe(true);
  });

  it('leaves unterminated delimiters as prose', () => {
    expect(splitMath('open \\(x^2')).toEqual([
      { kind: 'text', value: 'open \\(x^2', display: false },
    ]);
    expect(splitMath('open $$x')).toEqual([{ kind: 'text', value: 'open $$x', display: false }]);
  });
});

describe('renderMath', () => {
  it('typesets inline and display maths with KaTeX', () => {
    const inline = renderMath('x^2', false);
    expect(inline).toContain('katex');
    expect(inline).not.toContain('katex-display');

    const display = renderMath('\\frac{1}{2}', true);
    expect(display).toContain('katex-display');
  });

  it('does not throw on bad input', () => {
    expect(renderMath('\\not-a-command', false)).toContain('katex');
  });
});
