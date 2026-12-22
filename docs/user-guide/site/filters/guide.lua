-- Stage 1, run once over the whole book (all chapters concatenated), for one target
-- (GUIDE_TARGET=html|latex).  It numbers headings/figures/tables/equations, resolves
-- @fig: @tbl: @eq: @sec: @ch: cross-references, renders callouts and index terms, and
-- reports every problem to GUIDE_ERRORS_FILE so one build run lists them all.
local stringify = pandoc.utils.stringify
local TARGET = os.getenv('GUIDE_TARGET') or 'html'
local ERRFILE = os.getenv('GUIDE_ERRORS_FILE')

local function report(msg)
  if ERRFILE then
    local f = io.open(ERRFILE, 'a')
    if f then f:write(msg, '\n'); f:close() end
  else
    io.stderr:write('GUIDE-ERROR: ', msg, '\n')
  end
end

local function esc_html(s)
  return (s:gsub('&', '&amp;'):gsub('<', '&lt;'):gsub('>', '&gt;'):gsub('"', '&quot;'))
end

local function esc_tex(s)
  local map = {['\\'] = '\\textbackslash{}', ['&'] = '\\&', ['%'] = '\\%', ['$'] = '\\$',
               ['#'] = '\\#', ['_'] = '\\_', ['{'] = '\\{', ['}'] = '\\}',
               ['~'] = '\\textasciitilde{}', ['^'] = '\\textasciicircum{}'}
  return (s:gsub('[\\&%%$#_{}~^]', map))
end

local function slugify(s)
  s = s:lower():gsub('[^%w]+', '-'):gsub('^%-+', ''):gsub('%-+$', '')
  if s == '' then s = 'section' end
  return s
end

local function has_class(el, name)
  for _, c in ipairs(el.classes) do if c == name then return true end end
  return false
end

local function letter(n) return string.char(string.byte('A') + n - 1) end

-- ---------------------------------------------------------------- pass A: numbering
local labels = {}       -- id -> {kind=, num=, page=, text=}
local used_ids = {}
local state = {
  chapter_n = 0, appendix_n = 0, ch_slug = nil, ch_prefix = '0', ch_numbered = false,
  sec = {0, 0, 0, 0, 0, 0}, fig = 0, tbl = 0, eq = 0, idx = 0, errors = 0,
}

local function ch_page() return (state.ch_slug or 'index') .. '.html' end

local function register(id, kind, num, text)
  if id == nil or id == '' then return end
  if labels[id] then
    report('duplicate identifier "' .. id .. '" (used in chapter ' .. tostring(state.ch_slug) .. ')')
    return
  end
  labels[id] = {kind = kind, num = num, page = ch_page(), text = text}
end

local function numbered_header(h)
  if has_class(h, 'unnumbered') then return false end
  return true
end

local function pass_a_header(h)
  local id = h.identifier
  if h.level == 1 then
    state.ch_slug = id
    state.fig, state.tbl, state.eq = 0, 0, 0
    state.sec = {0, 0, 0, 0, 0, 0}
    if numbered_header(h) then
      if has_class(h, 'appendix') then
        state.appendix_n = state.appendix_n + 1
        state.ch_prefix = letter(state.appendix_n)
        state.ch_numbered = true
        h.attributes['data-number'] = state.ch_prefix
        register(id, 'ch', state.ch_prefix, 'Appendix ' .. state.ch_prefix)
      else
        state.chapter_n = state.chapter_n + 1
        state.ch_prefix = tostring(state.chapter_n)
        state.ch_numbered = true
        h.attributes['data-number'] = state.ch_prefix
        register(id, 'ch', state.ch_prefix, 'Chapter ' .. state.ch_prefix)
      end
    else
      state.ch_prefix = (state.chapter_n > 0 and state.appendix_n == 0) and tostring(state.chapter_n) or '0'
      state.ch_numbered = false
      register(id, 'ch', '', stringify(h.content))
    end
    used_ids[id] = true
    local alias = h.attributes['data-alias']
    if alias then
      h.attributes['data-alias'] = nil
      local l = labels[id]
      labels[alias] = {kind = l.kind, num = l.num, page = l.page, text = l.text, anchor = id}
    end
    return h
  end
  -- sections: in an unnumbered chapter, all sections are unnumbered
  local unnum = not state.ch_numbered or not numbered_header(h) or h.level > 4
  if unnum then
    if not has_class(h, 'unnumbered') then table.insert(h.classes, 'unnumbered') end
  else
    state.sec[h.level] = state.sec[h.level] + 1
    for i = h.level + 1, 6 do state.sec[i] = 0 end
    local parts = {state.ch_prefix}
    for i = 2, h.level do table.insert(parts, tostring(state.sec[i])) end
    h.attributes['data-number'] = table.concat(parts, '.')
  end
  if id == '' then
    id = state.ch_slug .. '-' .. slugify(stringify(h.content))
  elseif used_ids[id] then
    report('duplicate heading identifier "' .. id .. '" in chapter ' .. tostring(state.ch_slug))
  end
  local base, n = id, 1
  while used_ids[id] do n = n + 1; id = base .. '-' .. n end
  used_ids[id] = true
  h.identifier = id
  if h.attributes['data-number'] then
    register(h.identifier, 'sec', h.attributes['data-number'], 'Section ' .. h.attributes['data-number'])
  else
    register(h.identifier, 'sec', '', stringify(h.content))
  end
  return h
end

local function caption_text(cap)
  local s = ''
  if cap and cap.long then s = stringify(cap.long) end
  return (s:gsub('%s+', ' '))
end

local function pass_a_block(el)
  if el.t == 'Header' then
    return pass_a_header(el)
  elseif el.t == 'Figure' then
    state.fig = state.fig + 1
    local num = state.ch_prefix .. '.' .. state.fig
    el.attributes['data-num'] = num
    if caption_text(el.caption) == '' then
      report('figure ' .. num .. ' in chapter "' .. tostring(state.ch_slug) ..
             '" has no caption (write ![Caption](path){#fig:id})')
    end
    if el.identifier ~= '' then register(el.identifier, 'fig', num, 'Figure ' .. num) end
    return el
  elseif el.t == 'Table' then
    -- pandoc 3.1 leaves `{#tbl:id}` as text at the end of the caption: lift it into the id
    local cap = el.caption.long
    local last = cap[#cap]
    if last and (last.t == 'Plain' or last.t == 'Para') and #last.content > 0 then
      local tail = last.content[#last.content]
      if tail.t == 'Str' then
        local id = tail.text:match('^{#([%w:%-_%.]+)}$')
        if id then
          el.identifier = id
          last.content:remove(#last.content)
          if #last.content > 0 and last.content[#last.content].t == 'Space' then
            last.content:remove(#last.content)
          end
        end
      end
    end
    if caption_text(el.caption) == '' then
      -- a layout-only table inside a list or form description: left unnumbered
      return el
    end
    state.tbl = state.tbl + 1
    local num = state.ch_prefix .. '.' .. state.tbl
    el.attributes['data-num'] = num
    if el.identifier ~= '' then register(el.identifier, 'tbl', num, 'Table ' .. num) end
    return el
  elseif el.t == 'Para' then
    -- a display equation (optionally followed by {#eq:id}) alone in a paragraph
    local c = el.content
    local m = c[1]
    if m and m.t == 'Math' and m.mathtype == 'DisplayMath' then
      local id
      if #c == 3 and c[2].t == 'Space' and c[3].t == 'Str' then
        id = c[3].text:match('^{#(eq:[%w:%-_%.]+)}$')
      elseif #c == 2 and c[2].t == 'Str' then
        id = c[2].text:match('^{#(eq:[%w:%-_%.]+)}$')
      end
      if id then
        state.eq = state.eq + 1
        local num = state.ch_prefix .. '.' .. state.eq
        register(id, 'eq', num, 'Equation (' .. num .. ')')
        return pandoc.Div({pandoc.Para({m})},
                          pandoc.Attr(id, {'equation'}, {{'data-num', num}}))
      end
    end
  end
  return nil
end

-- ---------------------------------------------------------------- pass B: rendering
local XREF = {fig = true, tbl = true, eq = true, sec = true, ch = true}

local function xref_prefix(id)
  local p = id:match('^(%a+):')
  if p and XREF[p] then return p end
  return nil
end

local function label_for(id, prefix)
  if prefix == 'ch' then
    local slug = id:sub(4)
    if labels[id] then return labels[id], labels[id].anchor or slug end
    return labels[slug], slug
  end
  local l = labels[id]
  return l, (l and l.anchor) or id
end

local function render_ref(lab, id, suppress)
  local txt
  if suppress then
    txt = lab.kind == 'eq' and ('(' .. lab.num .. ')') or lab.num
  else
    txt = lab.text
  end
  if TARGET == 'latex' then
    local pre = ''
    if not suppress then
      pre = ({fig = 'Figure~', tbl = 'Table~', sec = 'Section~', eq = 'Equation~', ch = ''})[lab.kind] or ''
      if lab.kind == 'ch' then
        pre = (lab.text:match('^Appendix') and 'Appendix~' or 'Chapter~')
      end
    end
    local body
    if lab.kind == 'eq' then body = '(\\ref{' .. id .. '})' else body = '\\ref{' .. id .. '}' end
    if lab.kind == 'ch' and lab.num == '' then
      return pandoc.RawInline('latex', '\\hyperref[' .. id .. ']{' .. esc_tex(txt) .. '}')
    end
    return pandoc.RawInline('latex', pre .. body)
  end
  local target = lab.page
  if lab.kind ~= 'ch' then target = target .. '#' .. id end
  return pandoc.Link(pandoc.Str(txt), target, '', pandoc.Attr('', {'xref', 'xref-' .. lab.kind}))
end

local function pass_b_cite(c)
  local refs, other = {}, 0
  for _, cit in ipairs(c.citations) do
    local p = xref_prefix(cit.id)
    if p then table.insert(refs, {cit = cit, prefix = p}) else other = other + 1 end
  end
  if #refs == 0 then return nil end
  if other > 0 then
    report('a citation group mixes cross-references and bibliography keys: ' .. stringify(c.content))
    return nil
  end
  local out = pandoc.Inlines({})
  for i, r in ipairs(refs) do
    local lab, id = label_for(r.cit.id, r.prefix)
    if not lab then
      report('unresolved cross-reference @' .. r.cit.id .. ' (chapter "' .. tostring(state.ch_slug) .. '")')
      out:insert(pandoc.Str('??' .. r.cit.id .. '??'))
    else
      if i > 1 then out:insert(pandoc.Str(', ')) end
      out:insert(render_ref(lab, id, r.cit.mode == 'SuppressAuthor'))
    end
  end
  return out
end

local CALLOUTS = {note = 'Note', tip = 'Tip', warning = 'Warning', important = 'Important',
                  danger = 'Danger', example = 'Example', seealso = 'See also'}

local function pass_b_div(d)
  if has_class(d, 'equation') and d.attributes['data-num'] then
    local num = d.attributes['data-num']
    if TARGET == 'latex' then
      local math = d.content[1].content[1]
      local mt = math.text:gsub('^%s+', ''):gsub('%s+$', ''):gsub('\n%s*\n', '\n')
      math = {text = mt}
      local blocks = pandoc.List({pandoc.RawBlock('latex',
        '\\begin{equation}\\label{' .. d.identifier .. '}\n' .. math.text .. '\n\\end{equation}')})
      return blocks
    end
    d.content:insert(pandoc.RawBlock('html', '<span class="eq-number">(' .. num .. ')</span>'))
    return d
  end
  for _, cls in ipairs(d.classes) do
    local title = CALLOUTS[cls]
    if title then
      local custom = d.attributes['title']
      if custom and custom ~= '' then title = custom end
      if TARGET == 'latex' then
        local blocks = pandoc.List({pandoc.RawBlock('latex',
          '\\begin{callout}{' .. cls .. '}{' .. esc_tex(title) .. '}')})
        blocks:extend(d.content)
        blocks:insert(pandoc.RawBlock('latex', '\\end{callout}'))
        return blocks
      end
      local blocks = pandoc.List({pandoc.RawBlock('html',
        '<p class="admonition-title">' .. esc_html(title) .. '</p>')})
      blocks:extend(d.content)
      d.attributes['title'] = nil
      d.classes = {'admonition', cls}
      d.content = blocks
      d.attributes['data-kind'] = cls
      d.attributes['data-title'] = title
      return d
    end
  end
  return nil
end

local function pass_b_span(s)
  if has_class(s, 'kbd') then
    local out = pandoc.Inlines({})
    if TARGET == 'latex' then
      out:insert(pandoc.RawInline('latex', '\\guikbd{'))
      out:extend(s.content)
      out:insert(pandoc.RawInline('latex', '}'))
    else
      out:insert(pandoc.RawInline('html', '<kbd>'))
      out:extend(s.content)
      out:insert(pandoc.RawInline('html', '</kbd>'))
    end
    return out
  end
  if not has_class(s, 'idx') then return nil end
  local term = s.attributes['term']
  if not term or term == '' then term = (stringify(s.content):gsub('%s+', ' ')) end
  state.idx = state.idx + 1
  if TARGET == 'latex' then
    local segs = {}
    for seg in (term .. '!'):gmatch('(.-)!') do
      table.insert(segs, seg:lower():gsub('[@|"!]', '') .. '@' .. esc_tex(seg))
    end
    local out = pandoc.Inlines({})
    out:extend(s.content)
    out:insert(pandoc.RawInline('latex', '\\index{' .. table.concat(segs, '!') .. '}'))
    return out
  end
  s.identifier = 'idx-' .. state.ch_slug .. '-' .. state.idx
  s.attributes['data-term'] = term
  s.attributes['term'] = nil
  return s
end

local function pass_b_header(h)
  if h.level == 1 then state.ch_slug = h.identifier end
  if TARGET == 'html' and h.level > 1 and h.attributes['data-number'] then
    local num = pandoc.Span({pandoc.Str(h.attributes['data-number'])},
                            pandoc.Attr('', {'header-section-number'}))
    h.content:insert(1, pandoc.Space())
    h.content:insert(1, num)
  end
  return h
end

local function add_source(cap_blocks, src)
  if not src or src == '' or #cap_blocks == 0 then return end
  local c = cap_blocks[1].content
  if TARGET == 'latex' then
    c:insert(pandoc.RawInline('latex', '\\figsource{' .. esc_tex('Source: ' .. src) .. '}'))
  else
    c:insert(pandoc.Span({pandoc.Str('Source: ' .. src)}, pandoc.Attr('', {'fig-source'})))
  end
end

local function pass_b_figure(f)
  local img = nil
  f:walk({Image = function(i) img = img or i end})
  if img then
    add_source(f.caption.long, img.attributes['source'])
    img.attributes['source'] = nil
    f = f:walk({Image = function(i) i.attributes['source'] = nil; return i end})
  end
  local num = f.attributes['data-num']
  if TARGET == 'html' and num then
    local cap = f.caption.long
    if #cap > 0 and (cap[1].t == 'Plain' or cap[1].t == 'Para') then
      local lab = pandoc.Span({pandoc.Str('FIG ' .. num)}, pandoc.Attr('', {'caption-label'}))
      cap[1].content:insert(1, pandoc.Space())
      cap[1].content:insert(1, lab)
    end
  end
  return f
end

local function pass_b_table(t)
  local num = t.attributes['data-num']
  if TARGET == 'html' and num then
    local cap = t.caption.long
    if #cap > 0 and (cap[1].t == 'Plain' or cap[1].t == 'Para') then
      local lab = pandoc.Span({pandoc.Str('TBL ' .. num)}, pandoc.Attr('', {'caption-label'}))
      cap[1].content:insert(1, pandoc.Space())
      cap[1].content:insert(1, lab)
    end
  end
  return t
end

-- LaTeX only: inline code that may wrap (file names and identifiers are long) and plain code
-- blocks that wrap instead of running into the margin.
local function tex_code(c)
  if TARGET ~= 'latex' then return nil end
  local out = {}
  local prev = ''
  for ch in c.text:gmatch(utf8.charpattern) do
    if prev:match('^%l$') and ch:match('^%u$') then out[#out + 1] = '\\allowbreak{}' end
    out[#out + 1] = esc_tex(ch)
    if ch:match('^[/\\_%.%-:,%(%)=]$') then out[#out + 1] = '\\allowbreak{}' end
    prev = ch
  end
  return pandoc.RawInline('latex', '\\sfinline{' .. table.concat(out) .. '}')
end

local function tex_codeblock(cb)
  if TARGET ~= 'latex' or #cb.classes > 0 then return nil end
  return pandoc.RawBlock('latex', '\\begin{sfCode}\n\\begin{Verbatim}\n' .. cb.text ..
                         '\n\\end{Verbatim}\n\\end{sfCode}')
end

return {
  { traverse = 'topdown', Block = pass_a_block },
  {
    traverse = 'topdown',
    Header = pass_b_header,
    Figure = pass_b_figure,
    Table = pass_b_table,
    Div = pass_b_div,
    Span = pass_b_span,
    Cite = pass_b_cite,
    Code = tex_code,
    CodeBlock = tex_codeblock,
  },
}
