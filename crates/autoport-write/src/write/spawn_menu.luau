-- Autoport's VISE Menu page: a row that spawns each add-on that loaded, then each stock car a loaded
-- pack replaces.
-- Written by Autoport at every start.

local MenuBridge = require("menu_bridge")

local GIVE_UP_S = 5 -- seconds a model may take to load
local KEEP_S = 3 -- seconds the model stays loaded after the game took the request
local AHEAD_M = 6 -- the car goes this far in front of the player
local UP_M = 0.5 -- and this far up

local bridge = MenuBridge.new()
local page = bridge:add_menu("autoport_addons", "Autoport", "Spawn a car Autoport loads: its add-ons, then the stock cars its packs replace")
local by_hash: { [string]: string } = {}
local addon: { [string]: boolean } = {}
local wanted: string? = nil
local order: { model: string, phase: string, waited: number }? = nil

-- A row "<model> (<pack>)" that spawns the car; the model is also the name VISE Menu's own
-- "Spawn by Name" takes. Its description is the car's shown name, or else its pack.
local function row(id: string, about: string, pack: string)
    local model = vise.mm3_64(id)
    by_hash[model] = id
    page:add_action("spawn_" .. id, id .. " (" .. pack .. ")", about, function()
        wanted = model
    end)
end
-- A heading: script pages have no heading rows in VISE Menu, so a row that does nothing.
local function heading(id: string, label: string)
    page:add_action(id, label, "", function() end)
end
local replacements = {}
for _, a in ADDONS do
    addon[a.id] = true
end
-- One row per replaced car, naming every pack that changes it, in load order.
local by_car: { [string]: { id: string, about: string, pack: string } } = {}
for _, r in REPLACED do
    if addon[r.id] then
        continue
    end
    local car = by_car[r.id]
    if car == nil then
        car = { id = r.id, about = r.about, pack = r.pack }
        by_car[r.id] = car
        table.insert(replacements, car)
    elseif not string.find(", " .. car.pack .. ", ", ", " .. r.pack .. ", ", 1, true) then
        car.pack ..= ", " .. r.pack
        if car.about ~= r.about then
            car.about ..= ", " .. r.about
        end
    end
end
if #ADDONS > 0 then
    heading("addons", "--- Add-on vehicles (" .. #ADDONS .. "):")
end
for _, a in ADDONS do
    row(a.id, a.about, a.pack)
end
if #replacements > 0 then
    heading("replacements", "--- Replacement vehicles (" .. #replacements .. "):")
end
for _, r in replacements do
    row(r.id, r.about, r.pack)
end
bridge:sync(true)

local function call(name: string, sig: string, ...: any): any
    local ok, value = pcall(vise.native.call, name, sig, ...)
    return if ok then value else nil
end

-- Loads the wanted model, then asks the game's vehicle queue for it in front of the player.
local function spawn(dt: number)
    if order == nil and wanted ~= nil then
        call("STREAMING::REQUEST_MODEL", "u64->", wanted)
        order = { model = wanted, phase = "load", waited = 0 }
        wanted = nil
    end
    local o = order
    if o == nil then
        return
    end
    o.waited += dt
    local function done()
        call("STREAMING::SET_MODEL_AS_NO_LONGER_NEEDED", "u64->", o.model)
        order = nil
    end
    if o.phase == "made" then
        if o.waited > KEEP_S then
            done()
        end
        return
    end
    if not call("STREAMING::HAS_MODEL_LOADED", "u64->b", o.model) then
        if o.waited > GIVE_UP_S then
            vise.log("autoport: " .. by_hash[o.model] .. ": did not load in time")
            done()
        end
        return
    end
    local me = call("PLAYER::PLAYER_PED_ID", "->h")
    local at, x, y, z = pcall(vise.native.call, "ENTITY::GET_ENTITY_COORDS", "h,b->v3", me, true)
    local facing, fx, fy = pcall(vise.native.call, "ENTITY::GET_ENTITY_FORWARD_VECTOR", "h->v3", me)
    if not (at and facing) then
        done()
        return
    end
    local taken = call("VISE::_CREATE_VEHICLE", "u64,v3,f32->i32", o.model,
        x + fx * AHEAD_M, y + fy * AHEAD_M, z + UP_M, math.atan2(-fx, fy))
    if taken == 0 then
        return -- the queue is busy: ask again on the next tick
    end
    if taken == 1 then
        o.phase, o.waited = "made", 0
        return
    end
    vise.log("autoport: " .. by_hash[o.model] .. ": refused by the game")
    done()
end

vise.on_tick(function(dt: number)
    bridge:poll()
    if not vise.native.available() then
        return
    end
    spawn(dt)
end)
