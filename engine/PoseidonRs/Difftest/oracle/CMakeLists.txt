# C++ side of the Rust port's comparison tests. See engine/PoseidonRs/PORTING.md.
file(GLOB ORACLE_OPS CONFIGURE_DEPENDS ops/*.cpp)
add_executable(PoseidonOracle Oracle.cpp ${ORACLE_OPS})
target_include_directories(PoseidonOracle PRIVATE ${CMAKE_SOURCE_DIR}/engine ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(PoseidonOracle PRIVATE
    -Wl,--start-group Poseidon PoseidonGL33 PoseidonOpenAL -Wl,--end-group
)

# Give uninitialised locals a fixed value, so that C++ code that reads them is repeatable.
target_compile_options(Poseidon PRIVATE -ftrivial-auto-var-init=zero)
target_compile_options(PoseidonGL33 PRIVATE $<$<COMPILE_LANGUAGE:CXX>:-ftrivial-auto-var-init=zero>)

# The whole OpenGL backend on an OpenGL that only writes down the calls. It is built with
# POSEIDON_USE_RUST off and on, and the two programs are compared.
set(ORACLE_FAKED SDL_CreateWindow SDL_GL_CreateContext SDL_GL_DestroyContext SDL_GL_GetProcAddress
    SDL_GL_GetSwapInterval SDL_GL_SetSwapInterval SDL_GL_SwapWindow _Z22ImGui_ImplOpenGL3_InitPKc)
file(GLOB ORACLE_GL33 CONFIGURE_DEPENDS gl33/*.cpp)
add_executable(PoseidonOracleGL33 EXCLUDE_FROM_ALL Oracle.cpp ${ORACLE_GL33})
target_include_directories(PoseidonOracleGL33 PRIVATE ${CMAKE_SOURCE_DIR}/engine ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(PoseidonOracleGL33 PRIVATE
    -Wl,--start-group Poseidon PoseidonGL33 PoseidonOpenAL -Wl,--end-group
)
list(TRANSFORM ORACLE_FAKED PREPEND "-Wl,--wrap=")
target_link_options(PoseidonOracleGL33 PRIVATE ${ORACLE_FAKED})

# The network code on a network, a clock and threads that are made up, so that every run is the
# same. Also built with POSEIDON_USE_RUST off and on.
set(ORACLE_NET_FAKED socket bind sendto recvfrom select setsockopt getsockopt getsockname close
    gethostname gethostbyname clock_gettime nanosleep time pthread_create pthread_join
    pthread_mutex_lock pthread_mutex_unlock
    _ZNSt6chrono3_V212steady_clock3nowEv _ZNSt6chrono3_V212system_clock3nowEv)
file(GLOB ORACLE_NET CONFIGURE_DEPENDS net/*.cpp)
add_executable(PoseidonOracleNet EXCLUDE_FROM_ALL Oracle.cpp ${ORACLE_NET})
target_include_directories(PoseidonOracleNet PRIVATE ${CMAKE_SOURCE_DIR}/engine ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(PoseidonOracleNet PRIVATE
    -Wl,--start-group Poseidon PoseidonGL33 PoseidonOpenAL -Wl,--end-group
)
list(TRANSFORM ORACLE_NET_FAKED PREPEND "-Wl,--wrap=")
target_link_options(PoseidonOracleNet PRIVATE ${ORACLE_NET_FAKED})
