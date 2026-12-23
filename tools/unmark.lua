-- description: Remove a map tag that `mark` placed, by its id. Refuses tags that don't start with `[agent]`: those belong to a human.
-- input: id integer
-- access: act

for _, surface in pairs(game.surfaces) do
  for _, tag in pairs(game.forces.player.find_chart_tags(surface)) do
    if tag.tag_number == args.id then
      if tag.text:sub(1, 7) ~= "[agent]" then error("refused: a human placed that tag", 0) end
      tag.destroy()
      rcon.print("tag " .. args.id .. " removed")
      return
    end
  end
end
error("no tag with that id; someone may have removed it already", 0)
