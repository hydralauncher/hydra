-- LÖVE: SDL, OpenGL shaders, LuaJIT, threads, sound
local frames = 0
local function check(name, ok) print((ok and "ok: " or "FAILED: ") .. name); if not ok then love.event.quit(1) end end
function love.load()
  io.stdout:setvbuf("no"); print(love.getVersion()); print(love.graphics.getRendererInfo()); print(jit.version, jit.arch, jit.status())
  local h = 0; for i = 1, 2e8 do h = (h + i) % 1000003 end; check("LuaJIT " .. h, h == 179700)
  local t = love.thread.newThread("local n = 0; for i = 1, 1e7 do n = n + i end; love.thread.getChannel('x'):push(n)"); t:start(); check("thread", love.thread.getChannel("x"):demand(20) == 50000005000000)
  local c = love.graphics.newCanvas(64, 64); local s = love.graphics.newShader("vec4 effect(vec4 c, Image t, vec2 uv, vec2 p) { return vec4(p.x / 64.0, p.y / 64.0, 0.5, 1.0); }")
  love.graphics.setCanvas(c); love.graphics.setShader(s); love.graphics.rectangle("fill", 0, 0, 64, 64); love.graphics.setShader(); love.graphics.setCanvas()
  local r, g, b = c:newImageData():getPixel(32, 16); check(string.format("shader %.2f %.2f %.2f", r, g, b), math.abs(r - .5) < .02 and math.abs(g - .26) < .02 and math.abs(b - .5) < .02)
  local d = love.sound.newSoundData(4410, 44100, 16, 1); for i = 0, 4409 do d:setSample(i, 0) end; check("sound", love.audio.newSource(d):play())
end
function love.draw() love.graphics.print("Hydra " .. frames, 10, 10); frames = frames + 1; if frames == 200 then print("result: PASSED"); love.event.quit(0) end end
