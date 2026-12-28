import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import ReaderScreen from './reader';

function renderReader() {
  const Stub = createRoutesStub([
    { path: '/reader', Component: ReaderScreen },
    { path: '/library', Component: () => <div>Library route</div> },
  ]);
  return render(<Stub initialEntries={['/reader']} />);
}

describe('ReaderScreen', () => {
  it('shows sample reading without a document and explains why crop is unavailable', async () => {
    renderReader();
    const user = userEvent.setup();

    expect(screen.getByRole('heading', { name: 'Book II' })).toBeTruthy();
    expect(screen.getByText(/Begin the morning by saying to thyself/)).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Ask AI' }) as HTMLButtonElement).disabled).toBe(
      true,
    );

    await user.click(screen.getByRole('button', { name: 'Screenshot a passage' }));
    expect(screen.getByText('Screenshots are available for PDFs for now.')).toBeTruthy();
  });

  it('opens the contents dialog in the compact window class', async () => {
    const { layoutStore } = await import('../core/layout');
    layoutStore.setWidth(390);
    renderReader();
    const user = userEvent.setup();

    await user.click(await screen.findByRole('button', { name: 'Contents' }));
    expect(await screen.findByRole('dialog')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Book I' })).toBeTruthy();
  });
});
