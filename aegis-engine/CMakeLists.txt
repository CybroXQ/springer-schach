cmake_minimum_required(VERSION 3.16)
project(Aegis VERSION 1.0.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
  set(CMAKE_BUILD_TYPE Release CACHE STRING "Build type" FORCE)
endif()

option(AEGIS_NATIVE "Optimise for the build machine (-march=native); not portable" OFF)
option(AEGIS_BUILD_TESTS "Build the automated tests" ON)

find_package(Threads REQUIRED)

file(GLOB_RECURSE AEGIS_SOURCES CONFIGURE_DEPENDS
  ${CMAKE_CURRENT_SOURCE_DIR}/src/core/*.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/eval/*.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/search/*.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/uci/*.cpp)

add_library(aegis_core STATIC ${AEGIS_SOURCES})
target_include_directories(aegis_core PUBLIC ${CMAKE_CURRENT_SOURCE_DIR}/src)
target_link_libraries(aegis_core PUBLIC Threads::Threads)

if(MSVC)
  target_compile_options(aegis_core PUBLIC /W4 /permissive- /utf-8 /wd4244 /wd4267)
else()
  target_compile_options(aegis_core PUBLIC -Wall -Wextra -Wno-unused-parameter)
  if(AEGIS_NATIVE)
    target_compile_options(aegis_core PUBLIC -march=native)
  endif()
endif()

add_executable(aegis src/apps/main.cpp)
target_link_libraries(aegis PRIVATE aegis_core)

if(AEGIS_BUILD_TESTS)
  enable_testing()
  add_executable(aegis_tests tests/test_main.cpp)
  target_link_libraries(aegis_tests PRIVATE aegis_core)
  add_test(NAME core_and_search COMMAND aegis_tests)
  add_test(NAME perft_deep COMMAND aegis_tests --deep)
  set_tests_properties(perft_deep PROPERTIES LABELS "slow")
endif()
