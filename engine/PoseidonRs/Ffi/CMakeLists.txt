# Rust replacements for engine code, built by cargo and linked into Poseidon.
find_program(CARGO_EXECUTABLE cargo REQUIRED)

set(POSEIDON_RUST_TARGET_DIR ${CMAKE_BINARY_DIR}/cargo)
set(POSEIDON_RUST_LIB
    ${POSEIDON_RUST_TARGET_DIR}/release/${CMAKE_STATIC_LIBRARY_PREFIX}poseidon_ffi${CMAKE_STATIC_LIBRARY_SUFFIX})

# Always run cargo; it knows whether anything changed. Optimising all crates as one inlines the arithmetic of
# poseidon-core. Code that works on vectors gets up to a quarter faster.
add_custom_target(PoseidonRustBuild
    COMMAND ${CARGO_EXECUTABLE} build --release --locked --package poseidon-ffi
        --config profile.release.lto=true --config profile.release.codegen-units=1
        --manifest-path ${CMAKE_SOURCE_DIR}/Cargo.toml --target-dir ${POSEIDON_RUST_TARGET_DIR}
    BYPRODUCTS ${POSEIDON_RUST_LIB}
    USES_TERMINAL
    VERBATIM
)

add_library(PoseidonRust STATIC IMPORTED GLOBAL)
add_dependencies(PoseidonRust PoseidonRustBuild)
set_target_properties(PoseidonRust PROPERTIES
    IMPORTED_LOCATION ${POSEIDON_RUST_LIB}
    INTERFACE_INCLUDE_DIRECTORIES ${CMAKE_CURRENT_SOURCE_DIR}/include
    INTERFACE_COMPILE_DEFINITIONS POSEIDON_USE_RUST=1
)
if(WIN32)
    # What Rust's standard library needs from the system.
    set_property(TARGET PoseidonRust APPEND PROPERTY INTERFACE_LINK_LIBRARIES kernel32 ntdll userenv ws2_32 dbghelp)
endif()
