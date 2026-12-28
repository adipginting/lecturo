import { Navigate } from 'react-router';

export default function FallbackRoute() {
  return <Navigate to="/library" replace />;
}
