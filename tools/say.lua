-- description: Post a short message (max 200 characters) to the in-game chat, shown as `[agent] <message>`. A human must approve every call; it can't be undone. If they decline, don't retry or rephrase: tell them and ask what they want.
-- input: message string
-- access: ask

-- Count characters, not bytes: accents and emoji take several bytes each.
local _, length = args.message:gsub("[^\128-\191]", "")
if not args.message:find("%S") or length > 200 then error("message must be 1 to 200 characters", 0) end
game.print("[agent] " .. args.message)
rcon.print("posted to game chat")
