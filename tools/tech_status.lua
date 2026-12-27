-- description: Shows the player force's research: what is researched, what can be researched right now (with science-pack cost or the trigger that unlocks it), and optionally the unresearched prerequisite chain toward one target technology.
-- input: target string optional - technology name to show the path to, e.g. gun-turret or military
-- returns: JSON {current, researched_count, available:[{name, trigger?, count?, ingredients?:{pack:amount}, unlocks:[recipe]}], path?:[same shape, prerequisites first], researched:[name]}.
-- returns: trigger is the ResearchTrigger table (e.g. {type="craft-item", item=...}) for techs unlocked by doing something instead of science; count and ingredients are for lab research. available is sorted by name.
-- access: read
local f = game.forces.player
local function info(t)
  local o = {name = t.name, unlocks = {}}
  local trig = t.prototype.research_trigger
  if trig then
    local tt = {}
    for k, v in pairs(trig) do
      if type(v) == "string" or type(v) == "number" or type(v) == "boolean" then tt[k] = v
      elseif type(v) == "table" then tt[k] = v.name or v[1] or "?" else tt[k] = tostring(v) end
    end
    o.trigger = tt
  else
    o.count = t.research_unit_count
    local ing = {}
    for _, i in pairs(t.research_unit_ingredients) do ing[i.name] = i.amount end
    o.ingredients = ing
  end
  for _, e in pairs(t.prototype.effects or {}) do if e.type == "unlock-recipe" then o.unlocks[#o.unlocks + 1] = e.recipe end end
  return o
end
local avail, done = {}, {}
for name, t in pairs(f.technologies) do
  if t.researched then done[#done + 1] = name
  elseif t.enabled then
    local ok = true
    for _, p in pairs(t.prerequisites) do if not p.researched then ok = false break end end
    if ok then avail[#avail + 1] = info(t) end
  end
end
table.sort(avail, function(a, b) return a.name < b.name end)
table.sort(done)
local out = {current = f.current_research and f.current_research.name or nil, researched_count = #done, available = avail, researched = done}
if args.target then
  local t = f.technologies[args.target]
  if not t then error("no technology named " .. args.target, 0) end
  local path, seen = {}, {}
  local function walk(x)
    if seen[x.name] or x.researched then return end
    seen[x.name] = true
    for _, p in pairs(x.prerequisites) do walk(p) end
    path[#path + 1] = info(x)
  end
  walk(t)
  out.path = path
end
rcon.print(helpers.table_to_json(out))
