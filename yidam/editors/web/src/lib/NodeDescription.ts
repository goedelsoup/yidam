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

  const paragraphs = markdownToMdast(source).children.map((node, key) =>
    h('p', { key }, node.type === 'paragraph' ? node.children.map(inline) : literal(node)),
  )
  return h('div', { className: 'node-description' }, paragraphs)
}
