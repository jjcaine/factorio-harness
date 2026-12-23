-- description: Post a short message to the in-game chat, which everyone online sees as `[agent] <message>`. A human must approve every call; it can't be undone. If they decline, don't retry or rephrase: tell them and ask what they want.
-- input: message string - what to say, 1 to 200 characters; `[agent]` is added for you
-- returns: the text "posted to game chat". If a human said no, it fails with "declined by a human" and their reason.
-- access: ask

-- Count characters, not bytes: accents and emoji take several bytes each.
local _, length = args.message:gsub("[^\128-\191]", "")
if not args.message:find("%S") or length > 200 then error("message must be 1 to 200 characters", 0) end
game.print("[agent] " .. args.message)
rcon.print("posted to game chat")
