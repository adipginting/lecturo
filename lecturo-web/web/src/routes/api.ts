import type { ActionFunctionArgs, LoaderFunctionArgs } from 'react-router';
import { handleApi } from '../server/api';
import { errorCodes, errorResponse } from '../server/api/http';
import { getServerRuntime } from '../server/runtime';

/**
 * Resource route for `/api/*` (and `/health`): GET/HEAD arrive through the
 * loader, every other method through the action. The request is answered by
 * the same `handleApi` used by the production Node server; the runtime is
 * created lazily from the environment (migrations included) on first use.
 */
async function dispatch(request: Request): Promise<Response> {
  try {
    const runtime = await getServerRuntime();
    return await handleApi(request, runtime.context);
  } catch (error) {
    console.error('api route: server runtime did not start:', error);
    return errorResponse(500, errorCodes.internalError, 'The server could not start.');
  }
}

export async function loader({ request }: LoaderFunctionArgs): Promise<Response> {
  return dispatch(request);
}

export async function action({ request }: ActionFunctionArgs): Promise<Response> {
  return dispatch(request);
}
