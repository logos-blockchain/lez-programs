cmake_minimum_required(VERSION 3.21)
project(TokenUiTests LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 6.8 REQUIRED COMPONENTS Core Test)
qt_standard_project_setup(REQUIRES 6.8)
include(CTest)

# The Inspect records, without TokenUiBackend's generated Logos SDK: the modules' results
# are fed in directly.
qt_add_executable(token_wallet_definitions_test
    WalletDefinitionsTest.cpp
    ../../src/WalletDefinitions.cpp
    ../../src/WalletDefinitions.h
)
target_include_directories(token_wallet_definitions_test PRIVATE ../../src)
target_link_libraries(token_wallet_definitions_test PRIVATE Qt6::Core Qt6::Test)
add_test(NAME token_wallet_definitions COMMAND token_wallet_definitions_test)
