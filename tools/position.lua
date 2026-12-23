-- description: Where each online player's character is standing right now: name, planet, x, y. +x is east, +y is south. Call it again whenever you need a position; players move.
-- access: read

local out = {}
for _, p in pairs(game.connected_players) do
  -- physical_position is the character's body, even while the player looks at the map elsewhere.
  table.insert(out, {
    name = p.name,
    planet = p.physical_surface.name,
    x = math.floor(p.physical_position.x),
    y = math.floor(p.physical_position.y),
  })
end
if #out == 0 then
  rcon.print("nobody is online")
else
  rcon.print(helpers.table_to_json(out))
end
