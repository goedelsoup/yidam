import { lineCoverage } from '../../quality/lines';

// Shields endpoint for the README. A missing artifact has no percentage.
export function GET() {
  const lines = lineCoverage();
  return Response.json({
    schemaVersion: 1,
    label: 'CLI coverage',
    message: lines?.percent ?? 'unavailable',
    color: lines ? 'blue' : 'lightgrey',
  });
}
