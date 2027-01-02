import { createElement as h, type ReactNode } from 'react'
import { markdownToMdast, type MdastNode } from 'satteri'

// Corpus prose can contain arbitrary Markdown. Keep links, images, HTML and
// unsupported blocks as escaped source text, never as active page content.
export function NodeDescription({ source }: { source: string }) {
  function literal(node: MdastNode) {
    return source.slice(node.position?.start.offset, node.position?.end.offset)
  }

  function inline(node: MdastNode, key: number): ReactNode {
    switch (node.type) {
      case 'text':
        return node.value
      case 'strong':
      case 'emphasis':
        return h(node.type === 'strong' ? 'strong' : 'em', { key }, node.children.map(inline))
      case 'break':
        return h('br', { key })
      case 'inlineCode':
        return h('code', { key }, node.value)
      default:
        return literal(node)
    }
  }

  function block(node: MdastNode, key: number): ReactNode {
    switch (node.type) {
      case 'paragraph':
        return h('p', { key }, node.children.map(inline))
      case 'blockquote':
        return h('blockquote', { key }, node.children.map(block))
      case 'code':
        return h('pre', { key }, h('code', null, node.value))
      case 'thematicBreak':
        return h('hr', { key })
      default:
        return h('p', { key }, literal(node))
    }
  }

  return h('div', { className: 'ds-prose node-description' }, markdownToMdast(source).children.map(block))
}
