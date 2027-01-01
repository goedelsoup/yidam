import React from 'react';

export function FactList({ items }) {
  if (!items.length) return null;
  return (
    <dl className="ds-facts">
      {items.map(({ label, value, id }, index) => (
        <div key={id ?? index}>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}
