// Test records declared with `record`.

--- record-basic eval ---
#record person(name: str, id: str, advisor: str?, city: str = "Bremen") {
  let label(_ p: person) -> str = p.name + " (" + p.id + ")"
}
#let p = person(name: "A", id: "1")
#test(p.name, "A")
#test(p.id, "1")
#test(p.advisor, none)
#test(p.city, "Bremen")
#test(p.label(), "A (1)")
#test(person(name: "A", id: "1", city: "Oslo").city, "Oslo")
#test(repr(p), "person(name: \"A\", id: \"1\", advisor: none, city: \"Bremen\")")
#test(type(p), person)

--- record-equality eval ---
#record person(name: str, id: str)
#test(person(name: "A", id: "1"), person(name: "A", id: "1"))
#test(person(name: "A", id: "1") == person(name: "B", id: "1"), false)
#record other(name: str, id: str)
#test(person(name: "A", id: "1") == other(name: "A", id: "1"), false)

--- record-is eval ---
#record person(name: str)
#test(person(name: "A") is person, true)
#test(1 is person, false)
#test(person(name: "A") is content, false)

--- record-match eval ---
#record person(name: str, id: str)
#let p = person(name: "A", id: "1")
#test(match p { person(name: n, ..) => n }, "A")
#test(match p { person(name: "B", ..) => 1, _ => 2 }, 2)

--- record-display eval ---
#record person(name: str)
#test([#person(name: "A")].text, "person(name: \"A\")")

--- record-positional-field eval ---
#record point(_ x: int, _ y: int)
#test(point(1, 2).y, 2)

--- record-in-field-hint eval ---
#record person(name: str)
#record team(lead: person, members: array = ())
#test(team(lead: person(name: "A")).lead.name, "A")

--- record-in-field-hint-error eval ---
#record person(name: str)
#record team(lead: person)
// Error: 13-16 expected person, found string
#team(lead: "A")

--- record-hoisted eval ---
#let make(n) = person(name: n)
#record person(name: str)
#test(make("A").name, "A")

--- record-private eval ---
#private record secret(code: int)
#test(secret(code: 3).code, 3)

--- record-as-name eval ---
#let record = 1
#test(record, 1)
#let record(x) = x + 1
#test(record(2), 3)

--- record-set-error eval ---
#record person(name: str, city: str = "Bremen")
// Error: 2-26 records have no settable fields
// Hint: 2-26 person is a record, so it cannot be used in a set rule
#set person(city: "Oslo")

--- record-assign-error eval ---
#record person(name: str)
#let p = person(name: "A")
// Error: 3-4 cannot assign to a field of a record
// Hint: 3-4 create a new one with person(..)
#(p.name = "B")

--- record-missing-field eval ---
#record person(name: str)
// Error: 2-10 missing argument: name
// Hint: 2-10 pass it by name, as in `name: ..`
#person()

--- record-wrong-type eval ---
#record person(name: str)
// Error: 15-16 expected string, found integer
#person(name: 1)

--- record-unknown-field eval ---
#record person(name: str)
#let p = person(name: "A")
// Error: 4-9 record person does not have field `email` (it has `name`)
#p.email
