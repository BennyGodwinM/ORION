-- Stage 0, run once per chapter file: shift the author's headings down one level (a chapter's
-- own `#` is a section) and put the chapter title (front matter `title:`) in front as the
-- level-1 header carrying the chapter's slug as its identifier.
local stringify = pandoc.utils.stringify

function Pandoc(doc)
  local slug = stringify(doc.meta['guide-slug'])
  local kind = stringify(doc.meta['guide-kind'])
  local file = stringify(doc.meta['guide-file'])
  -- A chapter may open with its own `# Title {#id}` heading. It then duplicates the chapter
  -- title: drop it, keep its identifier as an alias of the chapter, and do not shift the rest.
  local alias = nil
  local first = doc.blocks[1]
  local blocks_in = doc.blocks
  local shifted
  if first and first.t == 'Header' and first.level == 1 then
    alias = first.identifier ~= '' and first.identifier or nil
    blocks_in = pandoc.List(doc.blocks)
    blocks_in:remove(1)
    if doc.meta.title == nil then doc.meta.title = pandoc.MetaInlines(first.content) end
    shifted = blocks_in
  else
    shifted = doc.blocks:walk({
      Header = function(h)
        h.level = math.min(h.level + 1, 6)
        return h
      end
    })
  end
  local classes = {'guide-chapter'}
  if kind == 'front' or kind == 'back' then table.insert(classes, 'unnumbered') end
  if kind == 'appendix' then table.insert(classes, 'appendix') end
  local title = doc.meta.title
  local inlines
  if type(title) == 'table' and title.t == 'MetaInlines' then
    inlines = pandoc.Inlines(title)
  else
    inlines = pandoc.Inlines({pandoc.Str(stringify(title))})
  end
  local hattrs = {{'data-file', file}}
  if alias then table.insert(hattrs, {'data-alias', alias}) end
  local head = pandoc.Header(1, inlines, pandoc.Attr(slug, classes, hattrs))
  local blocks = pandoc.List({head})
  blocks:extend(shifted)
  -- only the chapter's own content leaves this stage; the guide-* keys are build plumbing
  return pandoc.Pandoc(blocks, pandoc.Meta({}))
end
