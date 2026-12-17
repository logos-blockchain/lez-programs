cmake_minimum_required(VERSION 3.14)
project(StablecoinModuleTests LANGUAGES CXX)

enable_testing()
include(LogosTest)

find_library(STABLECOIN_FFI_LIBRARY
    NAMES stablecoin_ffi
    PATHS "${CMAKE_CURRENT_SOURCE_DIR}/../lib"
    NO_DEFAULT_PATH
    REQUIRED)

logos_test(
    NAME stablecoin_module_tests
    MODULE_SOURCES
        ../src/stablecoin_module_impl.cpp
        ../src/stablecoin_module_support.cpp
    TEST_SOURCES
        main.cpp
        stablecoin_module_support_test.cpp
        stablecoin_module_real_ffi_journey_test.cpp
    EXTRA_INCLUDES
        ../src
        ../ffi/include
    EXTRA_LINK_LIBS
        ${STABLECOIN_FFI_LIBRARY}
)
