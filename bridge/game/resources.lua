-- Ore patches near spawn, as [name, x, y, amount]. Changes slowly, so polled rarely.
local s = game.surfaces.nauvis
local out = {}
for _, e in pairs(s.find_entities_filtered{type = "resource", area = {{-400, -400}, {400, 400}}}) do
  table.insert(out, {e.name, math.floor(e.position.x), math.floor(e.position.y), e.amount})
end
rcon.print(helpers.table_to_json({resources = out}))
