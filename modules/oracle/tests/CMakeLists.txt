cmake_minimum_required(VERSION 3.14)
project(OracleModuleTests LANGUAGES CXX)

include(LogosTest)

logos_test(
    NAME oracle_module_helper_tests
    MODULE_SOURCES
        ../src/oracle_account_read.cpp
        ../src/oracle_program_binary.cpp
        ../src/oracle_transaction.cpp
    TEST_SOURCES
        main.cpp
        oracle_account_read_test.cpp
        oracle_program_binary_test.cpp
        oracle_transaction_test.cpp
    EXTRA_INCLUDES
        ../src
)

# The adapter against a stub lez_core (logos_sdk.h here) and a scripted oracle_ffi.
logos_test(
    NAME oracle_module_tests
    MODULE_SOURCES
        ../src/oracle_module_impl.cpp
        ../src/oracle_account_read.cpp
        ../src/oracle_program_binary.cpp
        ../src/oracle_transaction.cpp
    TEST_SOURCES
        main.cpp
        oracle_module_read_test.cpp
        oracle_module_operation_test.cpp
    MOCK_C_SOURCES
        mocks/mock_oracle_ffi.cpp
    EXTRA_INCLUDES
        ../src
        ../ffi/include
)
