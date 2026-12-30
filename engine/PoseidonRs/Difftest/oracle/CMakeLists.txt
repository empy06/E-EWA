# C++ side of the Rust port's comparison tests. See engine/PoseidonRs/PORTING.md.
file(GLOB ORACLE_OPS CONFIGURE_DEPENDS ops/*.cpp)
add_executable(PoseidonOracle Oracle.cpp ${ORACLE_OPS})
target_include_directories(PoseidonOracle PRIVATE ${CMAKE_SOURCE_DIR}/engine ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(PoseidonOracle PRIVATE
    -Wl,--start-group Poseidon PoseidonGL33 PoseidonOpenAL -Wl,--end-group
)

# Give uninitialised locals a fixed value, so that C++ code that reads them is repeatable.
target_compile_options(Poseidon PRIVATE -ftrivial-auto-var-init=zero)
