pub main() {
    mut map := Map<str, int>.()
    map.insert(f"hello", 1)
    println(map.get("hello")->Some{*it}.None{0})
    
    print("[")
    for i in 0u8..=10 {
        print(f"{i}, ")
    }
    println("]")
    
    print("[")
    list := [dyn]u8.[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    for el in &list[2..=6] {
        print(f"{el}, ")
    }
    println("]")
    println(f"{list:?}")
    println(f"{[1, 2, 3, 4]:?}")
}
