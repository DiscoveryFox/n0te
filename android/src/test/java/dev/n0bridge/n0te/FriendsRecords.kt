package dev.n0bridge.n0te

import uniffi.n0te_ffi.*

/** The engine's records with only what a test is about. */
internal fun testFriend(name: String, online: Boolean, open: String, seen: Long, shares: List<FriendShare>, rules: FriendRules, blocked: Boolean, odd: Boolean, inDoubt: Boolean, doubtsUs: Boolean) =
    FriendInfo(person = "p$name", name = name, colour = 0xFF3A86FFu, chat = "c$name", blocked = blocked, online = online, open = open, place = "", line = "", seen = seen.toULong(),
        devices = emptyList(), nodes = emptyList(), rules = rules, newer = false, odd = odd, inDoubt = inDoubt, doubtsUs = doubtsUs, heard = true, shares = shares)

internal fun testMessage(id: String, chat: String, person: String, name: String, mine: Boolean, at: Long, parts: List<FriendPart>, note: Boolean, done: Boolean, deleted: Boolean, edited: Boolean, late: Boolean, stage: FriendStage?) =
    FriendMessage(id = id, chat = chat, person = person, name = name, mine = mine, at = at.toULong(), cursor = id, parts = parts, reply = "", edited = edited, deleted = deleted, note = note, done = done, late = late,
        sent = stage?.let { FriendSent(it, "", "") }, each = emptyList(), signs = emptyList(), answers = 0u)

internal fun testMember(person: String, name: String, me: Boolean = false, online: Boolean = false, waiting: Boolean = false) =
    FriendsMember(person = person, name = name, colour = 0xFF3A86FFu, friend = !me, me = me, online = online, leaving = false, inDoubt = false, waiting = waiting)

internal fun testGroup(chat: String, name: String, members: List<FriendsMember> = emptyList(), founder: String = "pLea", out: Boolean = false, invited: String = "", study: FriendsStudy? = null) =
    FriendsGroup(chat = chat, name = name, founder = founder, members = members, out = out, invited = invited, study = study)

internal fun testChat(chat: String, title: String, group: Boolean, last: FriendMessage?, unread: Int, former: String = "") =
    FriendsChat(chat = chat, title = title, person = if (group || former.isNotEmpty()) "" else "p$title", group = group, unread = unread.toUInt(), quiet = false, last = last, typing = emptyList(), former = former)

internal fun testDevice(id: String, added: Long = 0, here: Boolean = false, brings: List<String> = emptyList(), off: List<String> = emptyList()) =
    FriendsDevice(id = id, name = "Gerät $id", node = "n$id", `this` = here, online = false, added = added.toULong(), heard = true, brings = brings, bringsOff = off.map { FriendsOffDevice(it, "Gerät $it", 0uL) })

internal fun testRequest(asked: Boolean, words: List<String>, confirmed: Boolean, confirmedThere: Boolean, again: Boolean) =
    FriendRequest(person = "pLea", name = "Lea", asked = asked, words = words, confirmed = confirmed, confirmedThere = confirmedThere, sameName = false, again = again)

internal fun testOverview(ready: Boolean = true, friends: List<FriendInfo> = emptyList(), groups: List<FriendsGroup> = emptyList(), chats: List<FriendsChat> = emptyList(), requests: List<FriendRequest> = emptyList(), on: Boolean = true, devices: List<FriendsDevice> = emptyList(), unclear: List<FriendsDevice> = emptyList(), paused: List<FriendsPausedDevice> = emptyList()) =
    FriendsOverview(ready = ready, trouble = "", removedHere = false, unclear = unclear, me = FriendsMe("me", "Ich", 0xFFE4572Eu, devices), friends = friends, requests = requests, chats = chats, groups = groups,
        settings = FriendsSettings(on = on, online = true, readMarks = true, relays = true, drive = true, carry = true, carriers = true, relayList = emptyList(), instant = false),
        ways = FriendsWays(relays = emptyList(), driveLinked = false, driveThings = 0u, driveBytes = 0uL, driveRests = 0uL, clockOff = 0L, carrying = 0u, carryingBytes = 0uL),
        unread = 0u, waiting = 0u, removed = emptyList(), newerOwn = false, paused = paused, twin = null)

internal fun testNews() = FriendsNews.Message(chat = "cLea", id = "1", person = "pLea", name = "Lea", title = "Lea", text = "Hi", quiet = false, ask = false, notebook = "", sheet = "")
