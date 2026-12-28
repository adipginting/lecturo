/**
 * A cancellation scope combining an optional parent signal with a timeout.
 * The caller disposes it to clear the timer and detach the listener.
 */
export interface SignalScope {
  readonly signal: AbortSignal;
  dispose(): void;
}

export function timeoutSignal(timeoutMs: number, parent?: AbortSignal): SignalScope {
  const controller = new AbortController();
  let disposed = false;

  const onParentAbort = (): void => {
    if (!controller.signal.aborted) controller.abort(parent?.reason);
  };
  if (parent) {
    if (parent.aborted) onParentAbort();
    else parent.addEventListener('abort', onParentAbort, { once: true });
  }

  const timer = setTimeout(() => {
    if (!controller.signal.aborted) {
      controller.abort(new Error(`timeout after ${timeoutMs}ms`));
    }
  }, timeoutMs);
  timer.unref?.();

  return {
    signal: controller.signal,
    dispose() {
      if (disposed) return;
      disposed = true;
      clearTimeout(timer);
      parent?.removeEventListener('abort', onParentAbort);
    },
  };
}

/** Combines signals into one that aborts when any input aborts. */
export function combineSignals(
  ...signals: readonly (AbortSignal | undefined | null)[]
): AbortSignal {
  const present = signals.filter((signal): signal is AbortSignal => signal != null);
  if (present.length === 0) return new AbortController().signal;
  if (present.length === 1) return present[0] as AbortSignal;
  if (typeof AbortSignal.any === 'function') return AbortSignal.any(present);

  const controller = new AbortController();
  for (const signal of present) {
    if (signal.aborted) {
      controller.abort(signal.reason);
      break;
    }
    signal.addEventListener(
      'abort',
      () => {
        if (!controller.signal.aborted) controller.abort(signal.reason);
      },
      { once: true },
    );
  }
  return controller.signal;
}
