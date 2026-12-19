//! Postfix expressions (GRAMMAR 5.9): index, slices, `?`, `.copy`, tuple fields and `->`.

postfix() {
    first := array[0]
    computed := array[i + 1]
    nested := matrix[row][column]
    ranged := array[start..end]
    inclusive := array[start..=end]
    open := array[start..]
    from := array[..end]
    everything := array[..]
    checked := read()?
    chained := open(path)?.read()?.parse()?
    copied := data.copy
    tupleField := pair.0
    nestedField := pair.0.1
    third := triple.2
    callResult := make().value
    mapped := result->Err{convert}
    typed := value.type
}

dereference() {
    value := *reference
    field := (*reference).field
    assign := &mut *reference
    callIndex := items()[0]
    members := object.field.list[2].name
    chainedCalls := object.first()[0].second()
}
