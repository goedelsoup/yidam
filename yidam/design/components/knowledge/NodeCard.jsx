import React from 'react';
import { MatchText } from '../../index.js';
import { ClaimMarker } from './ClaimMarker.jsx';

export function NodeCard({
  path, title, excerpt, match, outgoing = 0, incoming = 0,
  lineCount, lastModified, markers = [],
  isOpenQuestion = false, onClick, style: styleProp,
}) {
  const isInteractive = typeof onClick === 'function';

  return (
    <div
      onClick={onClick}
      data-ds-card={isInteractive ? 'interactive' : 'static'}
      style={{
        background: 'var(--surface-raised)',
        borderWidth: '1px', borderStyle: 'solid',
        borderRadius: 'var(--radius-xl)',
        padding: 'var(--panel-inset)',
        display: 'flex', flexDirection: 'column', gap: 'var(--node-gap)',
        alignSelf: 'stretch', minWidth: 0, overflowWrap: 'anywhere',
        cursor: isInteractive ? 'pointer' : 'default',
        transition: 'border-color var(--duration-fast) var(--ease-standard)',
        boxShadow: 'var(--shadow-xs)',
        ...styleProp,
      }}
    >
      <div>
        {(path || isOpenQuestion) && (
          <div style={{
            fontFamily: 'var(--font-mono)', fontSize: 'var(--reference-size)',
            lineHeight: 'var(--leading-normal)', color: 'var(--text-tertiary)',
            marginBottom: 'var(--node-heading-gap)',
          }}>
            {isOpenQuestion && <span style={{ color: 'var(--status-open-fg)', fontWeight: 'var(--weight-medium)' }}>? </span>}
            {path && <MatchText text={path} query={match} />}
          </div>
        )}
        <div className="ds-heading" style={{ fontSize: 'var(--node-title-size)' }}><MatchText text={title} query={match} /></div>
      </div>

      {excerpt && (
        <div style={{
          fontFamily: 'var(--font-serif)', fontSize: 'var(--node-excerpt-size)',
          color: 'var(--text-secondary)', lineHeight: 'var(--leading-relaxed)',
          maxWidth: 'var(--node-measure)',
          display: '-webkit-box', WebkitLineClamp: 3,
          WebkitBoxOrient: 'vertical', overflow: 'hidden',
        }}>
          <MatchText text={excerpt} query={match} />
        </div>
      )}

      {markers.length > 0 && (
        <div className="ds-row" style={{ fontSize: 'var(--text-base)' }}>
          {markers.map((type, i) => <ClaimMarker key={i} type={type} />)}
        </div>
      )}

      {/* Meta */}
      <div style={{
        display: 'flex', flexWrap: 'wrap', gap: 'var(--space-1) var(--space-4)', alignItems: 'center',
        lineHeight: 'var(--leading-normal)', fontVariantNumeric: 'tabular-nums',
        fontFamily: 'var(--font-ui)', fontSize: 'var(--text-xs)',
        color: 'var(--text-tertiary)', borderTop: '1px solid var(--border-subtle)',
        paddingTop: 'var(--space-3)', marginTop: 'auto',
      }}>
        <span title="Outgoing edges" style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
            <path d="M2 5h6M6 2.5l3 2.5-3 2.5" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round"/>
          </svg>
          {outgoing}
        </span>
        <span title="Incoming edges" style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
            <path d="M8 5H2M4 2.5L1 5l3 2.5" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" strokeLinejoin="round"/>
          </svg>
          {incoming}
        </span>
        {lineCount != null && <span>{lineCount} lines</span>}
        {lastModified && <span>{lastModified}</span>}
      </div>
    </div>
  );
}
