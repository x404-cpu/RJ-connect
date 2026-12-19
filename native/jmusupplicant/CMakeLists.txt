cmake_minimum_required(VERSION 3.20)
project(jmusupplicant LANGUAGES C)

# Offline native tests. Production builds use crates/jmu-core/build.rs.
set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
add_compile_options(/utf-8)
add_compile_definitions(_CRT_SECURE_NO_WARNINGS WIN32_LEAN_AND_MEAN)
file(GLOB crypto CONFIGURE_DEPENDS src/mentohust_encryption/*.c)
add_library(frames STATIC src/construct_eap_frames.c ${crypto})
target_include_directories(frames PUBLIC src)
target_link_libraries(frames PUBLIC ws2_32)
enable_testing()
add_executable(windows_frames tests/windows_frames.c)
target_link_libraries(windows_frames PRIVATE frames)
add_test(NAME windows_frames COMMAND windows_frames)

add_library(jmusupplicant STATIC src/windows/adapter.c src/windows/capture.c
                                 src/windows/auth.c src/windows/jmu.c)
target_link_libraries(jmusupplicant PUBLIC frames iphlpapi)

add_executable(windows_auth tests/windows_auth.c src/windows/auth.c)
target_link_libraries(windows_auth PRIVATE frames)
add_test(NAME windows_auth COMMAND windows_auth)
set_tests_properties(windows_auth PROPERTIES TIMEOUT 10)

add_executable(windows_adapter tests/windows_adapter.c)
target_link_libraries(windows_adapter PRIVATE jmusupplicant)
add_test(NAME windows_adapter COMMAND windows_adapter)
